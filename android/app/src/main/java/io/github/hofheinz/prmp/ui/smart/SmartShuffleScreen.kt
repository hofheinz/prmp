package io.github.hofheinz.prmp.ui.smart

import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.writeText
import io.github.hofheinz.prmp.smart.Facet
import io.github.hofheinz.prmp.smart.Outcome
import io.github.hofheinz.prmp.smart.Overview
import io.github.hofheinz.prmp.smart.Play
import io.github.hofheinz.prmp.smart.Preference
import io.github.hofheinz.prmp.smart.Reason
import io.github.hofheinz.prmp.smart.ReasonKind
import io.github.hofheinz.prmp.smart.Scored
import io.github.hofheinz.prmp.smart.Scoring
import io.github.hofheinz.prmp.smart.Stat
import io.github.hofheinz.prmp.ui.LocalNavigator
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.ClearHistory
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.Hint
import io.github.hofheinz.prmp.ui.components.LiveSlider
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import io.github.hofheinz.prmp.ui.components.TabPages
import io.github.hofheinz.prmp.ui.date
import io.github.hofheinz.prmp.ui.dateTime
import io.github.hofheinz.prmp.ui.launchPicker
import io.github.hofheinz.prmp.ui.plural
import io.github.hofheinz.prmp.ui.theme.fold
import io.github.hofheinz.prmp.ui.theme.unfold
import kotlinx.coroutines.launch

private enum class SmartTab(val label: Int) {
    SHUFFLE(R.string.smart_tab_shuffle),
    PREFERENCES(R.string.smart_tab_preferences),
    HISTORY(R.string.tab_history),
}

/** Smart shuffle: fill the queue, see the preferences behind it, manage the history. */
@Composable
fun SmartShuffleScreen(onBack: () -> Unit) {
    var tab by rememberSaveable { mutableStateOf(SmartTab.SHUFFLE) }
    Column(Modifier.fillMaxSize()) {
        AppBar(stringResource(R.string.smart_title), onBack, help = "smart-shuffle")
        TabPages(SmartTab.entries, tab, { it.label }, { tab = it }) { t ->
            ContentColumn {
                when (t) {
                    SmartTab.SHUFFLE -> ShuffleTab()
                    SmartTab.PREFERENCES -> PreferencesTab()
                    SmartTab.HISTORY -> HistoryTab()
                }
            }
        }
    }
}

// ---- formatting ----

@Composable
private fun counts(s: Stat): String = stringResource(
    R.string.smart_counts,
    plural(R.plurals.smart_finished, s.finished),
    plural(R.plurals.smart_partly, s.partial),
    plural(R.plurals.smart_skipped, s.skipped),
)

@Composable
private fun agoText(ms: Long): String = when {
    ms < Scoring.HOUR -> stringResource(R.string.ago_minutes, (ms / 60_000).coerceAtLeast(1))
    ms < 2 * Scoring.DAY -> stringResource(R.string.ago_hours, ms / Scoring.HOUR)
    else -> plural(R.plurals.ago_days, ms / Scoring.DAY)
}

/** A score term such as "+0.80", in the current locale. */
@Composable
fun signed(v: Double): String = String.format(LocalConfiguration.current.locales[0], "%+.2f", v)

/** Why smart shuffle picked something, in words (see [io.github.hofheinz.prmp.smart.ReasonKind]). */
@Composable
fun reasonText(r: Reason): String {
    val c = r.stat?.let { counts(it) }.orEmpty()
    return when (r.kind) {
        ReasonKind.TRACK -> stringResource(R.string.reason_track, c)
        ReasonKind.ALBUM -> stringResource(R.string.reason_album, r.subject, c)
        ReasonKind.ARTIST -> stringResource(R.string.reason_artist, r.subject, c)
        ReasonKind.GENRE -> stringResource(R.string.reason_genre, r.subject, c)
        ReasonKind.DECADE -> stringResource(R.string.reason_decade, r.subject, c)
        ReasonKind.FAV_TRACK -> stringResource(R.string.reason_fav_track)
        ReasonKind.FAV_ALBUM -> stringResource(R.string.reason_fav_album, r.subject)
        ReasonKind.FAV_ARTIST -> stringResource(R.string.reason_fav_artist, r.subject)
        ReasonKind.NEVER_PLAYED -> stringResource(R.string.reason_never_played)
        ReasonKind.NOT_RECENT -> plural(R.plurals.reason_not_recent, (r.ago / Scoring.DAY).toInt())
        ReasonKind.RECENT -> stringResource(R.string.reason_recent, agoText(r.ago))
        ReasonKind.ARTIST_RECENT -> stringResource(R.string.reason_artist_recent, r.subject, agoText(r.ago))
    }
}

@Composable
private fun valueColor(v: Double): Color =
    if (v >= 0) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.error

/** The terms of one track's score, one per line. */
@Composable
fun Reasons(s: Scored, modifier: Modifier = Modifier) {
    Column(modifier, verticalArrangement = Arrangement.spacedBy(4.dp)) {
        if (s.reasons.isEmpty()) {
            Text(stringResource(R.string.smart_no_reasons), style = MaterialTheme.typography.bodySmall)
        }
        s.reasons.forEach { r ->
            Row(verticalAlignment = Alignment.Top) {
                Text(reasonText(r), style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f))
                Text(signed(r.value), style = MaterialTheme.typography.bodySmall, color = valueColor(r.value), modifier = Modifier.padding(start = 12.dp))
            }
        }
    }
}

// ---- tabs ----

/** What a row of the three lists has at its end: a [word], in [color]. */
@Composable
private fun Entry(title: String, text: String, word: String, color: Color, modifier: Modifier = Modifier) = ListItem(
    headlineContent = { Text(title, maxLines = 1, overflow = TextOverflow.Ellipsis) },
    supportingContent = { Text(text, maxLines = 1, overflow = TextOverflow.Ellipsis) },
    trailingContent = { Text(word, color = color, style = MaterialTheme.typography.labelLarge) },
    modifier = modifier,
)

@Composable
private fun ShuffleTab() {
    val ctx = LocalContext.current
    val smart = ctx.app.smartShuffle
    val settings = ctx.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()
    val state by smart.state.collectAsStateWithLifecycle()
    val plays by produceState(-1, state.historyVersion) { value = smart.count() }
    var open by rememberSaveable { mutableStateOf<Long?>(null) }
    val nav = LocalNavigator.current

    ScrollList {
        item {
            Column(Modifier.padding(top = 12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Hint(stringResource(R.string.smart_intro))
                if (plays == 0) Hint(stringResource(R.string.smart_no_history))
                if (!prefs.recordHistory) Hint(stringResource(R.string.smart_recording_off))
                FlowRow(
                    Modifier.padding(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    itemVerticalAlignment = Alignment.CenterVertically,
                ) {
                    Button(onClick = { smart.fill(prefs.smartCount, AddMode.REPLACE, play = true) }, enabled = !state.busy) {
                        Text(stringResource(R.string.smart_replace_play))
                    }
                    OutlinedButton(onClick = { smart.fill(prefs.smartCount, AddMode.END, play = false) }, enabled = !state.busy) {
                        Text(stringResource(R.string.smart_add))
                    }
                    if (state.busy) CircularProgressIndicator(Modifier.size(24.dp), strokeWidth = 2.dp)
                }
                state.error?.let { Text(it, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(horizontal = 16.dp)) }
            }
        }
        item {
            ChoiceSetting(stringResource(R.string.smart_count), listOf(10, 25, 50, 100), prefs.smartCount, { it.toString() }) { n ->
                settings.update { it.copy(smartCount = n) }
            }
            val name = stringResource(R.string.smart_adventure)
            LiveSlider(
                prefs.smartAdventure,
                { v -> settings.update { it.copy(smartAdventure = v) } },
                Modifier.padding(horizontal = 16.dp),
                name = name,
            ) { Text(name, style = MaterialTheme.typography.bodyLarge) }
            Row(Modifier.padding(horizontal = 16.dp)) {
                Text(stringResource(R.string.smart_familiar), style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f))
                Text(stringResource(R.string.smart_adventurous), style = MaterialTheme.typography.bodySmall)
            }
            SwitchSetting(R.string.smart_top_up, prefs.smartTopUp, R.string.smart_top_up_detail) { on -> settings.update { it.copy(smartTopUp = on) } }
        }
        if (state.picks.isEmpty()) return@ScrollList
        item { SectionTitle(stringResource(R.string.smart_last_picks)) }
        items(state.picks, key = { it.track.id }) { s ->
            val c = state.catalog
            val expanded = open == s.track.id
            val line = listOfNotNull(c?.artistOf(s.track), c?.albumOf(s.track)?.title).joinToString(" · ")
            Entry(s.track.title, line, signed(s.score), valueColor(s.score), Modifier.clickable { open = if (expanded) null else s.track.id })
            AnimatedVisibility(expanded, enter = unfold(), exit = fold()) {
                Column(Modifier.padding(horizontal = 16.dp)) {
                    Reasons(s)
                    TextButton(onClick = { nav.trackInfo(s.track.id) }) { Text(stringResource(R.string.info_title)) }
                }
            }
        }
    }
}

private val facetLabels = mapOf(
    Facet.ARTIST to R.string.facet_artist,
    Facet.ALBUM to R.string.facet_album,
    Facet.GENRE to R.string.facet_genre,
    Facet.DECADE to R.string.facet_decade,
    Facet.TRACK to R.string.facet_track,
)

@Composable
private fun PreferencesTab() {
    val smart = LocalContext.current.app.smartShuffle
    val state by smart.state.collectAsStateWithLifecycle()
    val overview by produceState<Overview?>(null, state.historyVersion) { value = smart.overview() }
    val o = overview ?: return Loading()
    val first = o.profile.firstPlay ?: return EmptyText(stringResource(R.string.smart_summary_empty))
    ScrollList {
        item { Hint(pluralStringResource(R.plurals.smart_summary, o.profile.plays, o.profile.plays, date(first / 1000)), Modifier.padding(top = 12.dp)) }
        for (facet in listOf(Facet.ARTIST, Facet.ALBUM, Facet.GENRE, Facet.DECADE, Facet.TRACK)) {
            val liked = o.liked[facet].orEmpty()
            val disliked = o.disliked[facet].orEmpty()
            if (liked.isEmpty() && disliked.isEmpty()) continue
            item(key = facet.name) { SectionTitle(stringResource(facetLabels.getValue(facet))) }
            preferenceRows(facet, R.string.smart_liked, liked)
            preferenceRows(facet, R.string.smart_disliked, disliked)
        }
        item {
            SectionTitle(stringResource(R.string.smart_how_title), line = true)
            Hint(stringResource(R.string.smart_how))
        }
    }
}

private fun LazyListScope.preferenceRows(facet: Facet, title: Int, rows: List<Preference>) {
    if (rows.isEmpty()) return
    item(key = "${facet.name}-$title") { Hint(stringResource(title)) }
    items(rows, key = { "${facet.name}-$title-${it.name}" }) { p ->
        val name = if (facet == Facet.DECADE) stringResource(R.string.smart_decade, p.name) else p.name
        Entry(name, counts(p.stat), signed(p.weight), valueColor(p.weight))
    }
}

@Composable
private fun HistoryTab() {
    val ctx = LocalContext.current
    val smart = ctx.app.smartShuffle
    val settings = ctx.app.settings
    val repo = ctx.app.repository
    val prefs by settings.state.collectAsStateWithLifecycle()
    val state by smart.state.collectAsStateWithLifecycle()
    val plays by produceState(emptyList<Play>(), state.historyVersion) { value = smart.recent() }
    val total by produceState(0, state.historyVersion) { value = smart.count() }
    val scope = rememberCoroutineScope()

    fun save(uri: Uri?, json: Boolean) {
        uri ?: return
        scope.launch { repo.message(if (ctx.writeText(uri, smart.export(json))) R.string.smart_exported else R.string.file_unwritable) }
    }
    val exportJson = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { save(it, true) }
    val exportCsv = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { save(it, false) }

    ScrollList {
        item {
            SwitchSetting(R.string.smart_record, prefs.recordHistory, R.string.smart_record_detail) { on -> settings.update { it.copy(recordHistory = on) } }
            Hint(plural(R.plurals.settings_smart_detail, total))
            if (total > 0) {
                FlowRow(Modifier.padding(horizontal = 4.dp)) {
                    TextButton(onClick = { exportJson.launchPicker(ctx, "prmp-history.json") }) { Text(stringResource(R.string.smart_export_json)) }
                    TextButton(onClick = { exportCsv.launchPicker(ctx, "prmp-history.csv") }) { Text(stringResource(R.string.smart_export_csv)) }
                    ClearHistory(R.string.smart_clear_text) { scope.launch { smart.clearHistory() } }
                }
                SectionTitle(stringResource(R.string.smart_recent_plays))
            }
        }
        items(plays, key = { "${it.startedAt}-${it.key}" }) { PlayRow(it) }
    }
}

@Composable
private fun PlayRow(p: Play) {
    val (word, color) = when (p.outcome) {
        Outcome.FINISHED -> R.string.outcome_finished to MaterialTheme.colorScheme.primary
        Outcome.PARTIAL -> R.string.outcome_partial to MaterialTheme.colorScheme.onSurfaceVariant
        Outcome.SKIPPED -> R.string.outcome_skipped to MaterialTheme.colorScheme.error
    }
    Entry(p.title, "${p.artist} · ${dateTime(p.startedAt / 1000)}", stringResource(word), color)
}

/** For other screens: why smart shuffle would pick a track now. */
@Composable
fun SmartExplanation(trackId: Long, content: @Composable ColumnScope.(Scored) -> Unit) {
    val smart = LocalContext.current.app.smartShuffle
    val scored by produceState<Scored?>(null, trackId) { value = runCatching { smart.explain(trackId) }.getOrNull() }
    scored?.let { Column { content(it) } }
}
