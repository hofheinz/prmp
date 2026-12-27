package io.github.hofheinz.prmp.ui.smart

import androidx.compose.ui.text.style.TextAlign
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.data.parts
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.launchPicker
import io.github.hofheinz.prmp.ui.theme.fold
import io.github.hofheinz.prmp.ui.theme.unfold
import android.net.Uri
import android.text.format.DateUtils
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.PrimaryTabRow
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Slider
import androidx.compose.material3.Switch
import androidx.compose.material3.Tab
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.app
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
import kotlinx.coroutines.launch
import io.github.hofheinz.prmp.ui.plural

private enum class SmartTab(val label: Int) {
    SHUFFLE(R.string.smart_tab_shuffle),
    PREFERENCES(R.string.smart_tab_preferences),
    HISTORY(R.string.smart_tab_history),
}

/** Smart shuffle: fill the queue, see the preferences behind it, manage the history. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SmartShuffleScreen(onBack: () -> Unit) {
    var tab by rememberSaveable { mutableStateOf(SmartTab.SHUFFLE) }
    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = { Text(stringResource(R.string.smart_title)) },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = { HelpAction("smart-shuffle") },
        )
        PrimaryTabRow(selectedTabIndex = tab.ordinal) {
            SmartTab.entries.forEach { t ->
                Tab(selected = t == tab, onClick = { tab = t }, text = { Text(stringResource(t.label), maxLines = 2, textAlign = TextAlign.Center) })
            }
        }
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            Box(Modifier.widthIn(max = 760.dp).fillMaxSize()) {
                when (tab) {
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

@Composable
private fun ShuffleTab() {
    val ctx = LocalContext.current
    val smart = ctx.app.smartShuffle
    val settings = ctx.app.settings
    val prefs by settings.state.collectAsStateWithLifecycle()
    val state by smart.state.collectAsStateWithLifecycle()
    val snap by ctx.app.repository.status.collectAsStateWithLifecycle()
    val supported = snap.parts?.contains(Part.MUSIC) != false
    val plays by produceState(-1, state.historyVersion) { value = smart.count() }
    var adventure by remember(prefs.smartAdventure) { mutableFloatStateOf(prefs.smartAdventure) }
    var open by remember { mutableStateOf<Long?>(null) }
    val nav = LocalNavigator.current

    LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp)) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(stringResource(R.string.smart_intro), style = MaterialTheme.typography.bodyMedium)
                if (plays == 0) Hint(stringResource(R.string.smart_no_history))
                if (!prefs.recordHistory) Hint(stringResource(R.string.smart_recording_off))
                if (!supported) Hint(stringResource(R.string.smart_needs_player))

                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Button(onClick = { smart.fill(prefs.smartCount, AddMode.REPLACE, play = true) }, enabled = supported && !state.busy) {
                        Text(stringResource(R.string.smart_replace_play))
                    }
                    OutlinedButton(onClick = { smart.fill(prefs.smartCount, AddMode.END, play = false) }, enabled = supported && !state.busy) {
                        Text(stringResource(R.string.smart_add))
                    }
                }
                if (state.busy) CircularProgressIndicator(Modifier.align(Alignment.CenterHorizontally))
                state.error?.let { Text(it, color = MaterialTheme.colorScheme.error) }


                Text(stringResource(R.string.smart_count), style = MaterialTheme.typography.titleSmall)
                val counts = listOf(10, 25, 50, 100)
                SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
                    counts.forEachIndexed { i, n ->
                        SegmentedButton(
                            selected = prefs.smartCount == n,
                            onClick = { settings.update { it.copy(smartCount = n) } },
                            shape = SegmentedButtonDefaults.itemShape(i, counts.size),
                        ) { Text(n.toString()) }
                    }
                }

                Text(stringResource(R.string.smart_adventure), style = MaterialTheme.typography.titleSmall)
                Slider(
                    value = adventure,
                    onValueChange = { adventure = it },
                    onValueChangeFinished = { settings.update { it.copy(smartAdventure = adventure) } },
                )
                Row {
                    Text(stringResource(R.string.smart_familiar), style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f))
                    Text(stringResource(R.string.smart_adventurous), style = MaterialTheme.typography.bodySmall)
                }

                ListItem(
                    headlineContent = { Text(stringResource(R.string.smart_top_up)) },
                    supportingContent = { Text(stringResource(R.string.smart_top_up_detail)) },
                    trailingContent = { Switch(prefs.smartTopUp, { on -> settings.update { it.copy(smartTopUp = on) } }) },
                    modifier = Modifier.clickable { settings.update { it.copy(smartTopUp = !it.smartTopUp) } },
                )

            }
        }
        if (state.picks.isNotEmpty()) {
            item {
                Text(
                    stringResource(R.string.smart_last_picks),
                    style = MaterialTheme.typography.titleMedium,
                    modifier = Modifier.padding(top = 24.dp, bottom = 4.dp),
                )
            }
            items(state.picks, key = { it.track.id }) { s ->
                val c = state.catalog
                val expanded = open == s.track.id
                Column(Modifier.fillMaxWidth().clickable { open = if (expanded) null else s.track.id }.padding(vertical = 8.dp)) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Column(Modifier.weight(1f)) {
                            Text(s.track.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
                            Text(
                                listOfNotNull(c?.artistOf(s.track), c?.albumOf(s.track)?.title).joinToString(" · "),
                                style = MaterialTheme.typography.bodySmall,
                                color = MaterialTheme.colorScheme.onSurfaceVariant,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                        Text(signed(s.score), color = valueColor(s.score), style = MaterialTheme.typography.labelLarge)
                    }
                    AnimatedVisibility(expanded, enter = unfold(), exit = fold()) {
                        Column {
                            Reasons(s, Modifier.padding(top = 8.dp, start = 12.dp))
                            TextButton(onClick = { nav.trackInfo(s.track.id) }) { Text(stringResource(R.string.info_title)) }
                        }
                    }
                }
                HorizontalDivider()
            }
        }
    }
}

@Composable
private fun Hint(text: String) {
    Card(Modifier.fillMaxWidth()) { Text(text, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.padding(12.dp)) }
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
    val o = overview ?: return Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
    LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp)) {
        item {
            val first = o.profile.firstPlay
            Text(
                if (first == null) stringResource(R.string.smart_summary_empty)
                else pluralStringResource(R.plurals.smart_summary, o.profile.plays, o.profile.plays, DateUtils.formatDateTime(LocalContext.current, first, DateUtils.FORMAT_SHOW_DATE)),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        for (facet in listOf(Facet.ARTIST, Facet.ALBUM, Facet.GENRE, Facet.DECADE, Facet.TRACK)) {
            val liked = o.liked[facet].orEmpty()
            val disliked = o.disliked[facet].orEmpty()
            if (liked.isEmpty() && disliked.isEmpty()) continue
            item(key = facet.name) {
                Text(stringResource(facetLabels.getValue(facet)), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 24.dp))
            }
            preferenceRows(facet, R.string.smart_liked, liked)
            preferenceRows(facet, R.string.smart_disliked, disliked)
        }
        item {
            Card(Modifier.fillMaxWidth().padding(top = 24.dp)) {
                Column(Modifier.padding(16.dp)) {
                    Text(stringResource(R.string.smart_how_title), style = MaterialTheme.typography.titleSmall)
                    Spacer(Modifier.height(8.dp))
                    Text(stringResource(R.string.smart_how), style = MaterialTheme.typography.bodySmall)
                }
            }
        }
    }
}

private fun LazyListScope.preferenceRows(facet: Facet, title: Int, rows: List<Preference>) {
    if (rows.isEmpty()) return
    item(key = "${facet.name}-$title") {
        Text(
            stringResource(title),
            style = MaterialTheme.typography.labelLarge,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 8.dp, bottom = 4.dp),
        )
    }
    items(rows, key = { "${facet.name}-$title-${it.name}" }) { p ->
        Row(Modifier.fillMaxWidth().padding(vertical = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                val name = if (facet == Facet.DECADE) stringResource(R.string.reason_decade, p.name, "").trimEnd(' ', ':') else p.name
                Text(name, maxLines = 1, overflow = TextOverflow.Ellipsis)
                Text(counts(p.stat), style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)
            }
            Text(signed(p.weight), color = valueColor(p.weight), fontWeight = FontWeight.Medium)
        }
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
    var confirm by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val exported = stringResource(R.string.smart_exported)

    fun save(uri: Uri?, json: Boolean) {
        uri ?: return
        scope.launch {
            try {
                val text = smart.export(json)
                kotlinx.coroutines.withContext(kotlinx.coroutines.Dispatchers.IO) {
                    ctx.contentResolver.openOutputStream(uri, "wt")?.use { it.write(text.toByteArray(Charsets.UTF_8)) }
                }
                repo.message(exported)
            } catch (e: Exception) {
                repo.message(e.message ?: e.toString())
            }
        }
    }
    val exportJson = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("application/json")) { save(it, true) }
    val exportCsv = rememberLauncherForActivityResult(ActivityResultContracts.CreateDocument("text/csv")) { save(it, false) }

    LazyColumn(Modifier.fillMaxSize(), contentPadding = androidx.compose.foundation.layout.PaddingValues(16.dp)) {
        item {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                ListItem(
                    headlineContent = { Text(stringResource(R.string.smart_record)) },
                    supportingContent = { Text(stringResource(R.string.smart_record_detail)) },
                    trailingContent = { Switch(prefs.recordHistory, { on -> settings.update { it.copy(recordHistory = on) } }) },
                    modifier = Modifier.clickable { settings.update { it.copy(recordHistory = !it.recordHistory) } },
                )
                Text(pluralStringResource(R.plurals.settings_smart_detail, total, total), style = MaterialTheme.typography.bodyMedium)
                FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(onClick = { exportJson.launchPicker(ctx, "prmp-history.json") }, enabled = total > 0) { Text(stringResource(R.string.smart_export_json)) }
                    OutlinedButton(onClick = { exportCsv.launchPicker(ctx, "prmp-history.csv") }, enabled = total > 0) { Text(stringResource(R.string.smart_export_csv)) }
                    OutlinedButton(onClick = { confirm = true }, enabled = total > 0) { Text(stringResource(R.string.smart_delete)) }
                }
                if (plays.isNotEmpty()) {
                    Text(stringResource(R.string.smart_recent_plays), style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(top = 16.dp))
                }
            }
        }
        items(plays, key = { "${it.startedAt}-${it.key}" }) { p -> PlayRow(p) }
    }

    if (confirm) {
        AlertDialog(
            onDismissRequest = { confirm = false },
            text = { Text(pluralStringResource(R.plurals.smart_delete_confirm, total, total)) },
            confirmButton = {
                TextButton(onClick = {
                    confirm = false
                    scope.launch { smart.clearHistory() }
                }) { Text(stringResource(R.string.action_delete)) }
            },
            dismissButton = { TextButton(onClick = { confirm = false }) { Text(stringResource(R.string.action_cancel)) } },
        )
    }
}

@Composable
private fun PlayRow(p: Play) {
    val ctx = LocalContext.current
    Row(Modifier.fillMaxWidth().padding(vertical = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        Column(Modifier.weight(1f)) {
            Text(p.title, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                "${p.artist} · " + DateUtils.formatDateTime(ctx, p.startedAt, DateUtils.FORMAT_SHOW_DATE or DateUtils.FORMAT_SHOW_TIME or DateUtils.FORMAT_ABBREV_ALL),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        val (label, color) = when (p.outcome) {
            Outcome.FINISHED -> R.string.outcome_finished to MaterialTheme.colorScheme.primary
            Outcome.PARTIAL -> R.string.outcome_partial to MaterialTheme.colorScheme.onSurfaceVariant
            Outcome.SKIPPED -> R.string.outcome_skipped to MaterialTheme.colorScheme.error
        }
        Text(stringResource(label), color = color, style = MaterialTheme.typography.labelMedium, modifier = Modifier.padding(start = 8.dp))
    }
}

/** For other screens: why smart shuffle would pick a track now. */
@Composable
fun SmartExplanation(trackId: Long, content: @Composable ColumnScope.(Scored) -> Unit) {
    val smart = LocalContext.current.app.smartShuffle
    val scored by produceState<Scored?>(null, trackId) { value = runCatching { smart.explain(trackId) }.getOrNull() }
    scored?.let { Column { content(it) } }
}
