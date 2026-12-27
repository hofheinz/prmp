package io.github.hofheinz.prmp.ui.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Button
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.clock
import io.github.hofheinz.prmp.ui.dayLabel
import io.github.hofheinz.prmp.ui.dayStart
import kotlinx.coroutines.CancellationException

/**
 * A programme's details, from the illustrated TV guide or a search in it:
 * its picture, times, the whole description, and what can be done with it.
 * [p] may have its description cut short; the whole one is fetched.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun ProgrammeSheet(
    channel: Channel,
    p: Programme,
    rec: Recording?,
    now: Long,
    canRecord: Boolean,
    mediathek: Boolean,
    onWatch: () -> Unit,
    onChannel: () -> Unit,
    onDismiss: () -> Unit,
) {
    val repo = LocalContext.current.app.repository
    val whole by produceState(p, channel.id, p.start) {
        try {
            repo.api?.guide(channel.id, p.start, p.start + 1)?.programmes?.firstOrNull { it.start == p.start }?.let { value = it }
        } catch (e: CancellationException) {
            throw e
        } catch (_: Exception) {
            // What is known already is shown.
        }
    }
    val on = p.runsAt(now)
    val faint = MaterialTheme.colorScheme.onSurfaceVariant
    DetailsSheet(
        p.title,
        onDismiss,
        above = {
            if (p.image != null) {
                GuidePicture(
                    p,
                    MaterialTheme.shapes.large,
                    MaterialTheme.colorScheme.surfaceContainerHighest,
                    Modifier.fillMaxWidth().aspectRatio(16f / 9),
                    large = true,
                )
                Spacer(Modifier)
            }
            p.kindOf?.let { KindName(it) }
        },
    ) {
        whole.subtitle?.let { Text(it, style = MaterialTheme.typography.titleMedium) }
        Text(
            "${dayLabel(dayStart(p.start), dayStart(now))} · ${clock(p.start)}–${clock(p.stop)} · ${channel.name}",
            style = MaterialTheme.typography.bodyMedium,
        )
        Text(
            listOfNotNull(whole.details(), stringResource(R.string.guide_minutes, ((p.stop - p.start) / 60).toInt())).joinToString(" · "),
            style = MaterialTheme.typography.bodyMedium,
            color = faint,
        )
        if (on) RunBar(p, now, Modifier.padding(vertical = 4.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
            if (on) {
                Button(onClick = {
                    onDismiss()
                    onWatch()
                }) {
                    Icon(Icons.Filled.PlayArrow, null)
                    Spacer(Modifier.width(8.dp))
                    Text(stringResource(R.string.tv_guide_watch))
                }
            }
            if (canRecord && p.stop > now) RecordButton(channel, whole, rec, guessed = false, now = now)
            if (mediathek && whole.inMediathek(now)) MediathekButton(whole)
        }
        whole.desc?.let { Text(it, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(top = 4.dp)) }
        whole.access()?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = faint) }
        TextButton(onClick = onChannel) { Text(stringResource(R.string.guide_all_on, channel.name)) }
    }
}

/** The details of a programme or a recording, in a sheet from the bottom: [above] its [title], and the rest below. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
internal fun DetailsSheet(
    title: String,
    onDismiss: () -> Unit,
    above: @Composable ColumnScope.() -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(
            Modifier.fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            above()
            Text(title, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, modifier = Modifier.semantics { heading() })
            content()
        }
    }
}

/** The kind of a programme in its colour, as in the guide. */
@Composable
private fun KindName(kind: Kind) {
    val dark = MaterialTheme.colorScheme.background.luminance() < 0.5f
    Text(
        stringResource(kind.label).uppercase(),
        style = MaterialTheme.typography.labelLarge.copy(fontFamily = Condensed, fontWeight = FontWeight.Bold),
        color = (if (dark) kind.dark else kind.light) ?: MaterialTheme.colorScheme.onSurface,
    )
}
