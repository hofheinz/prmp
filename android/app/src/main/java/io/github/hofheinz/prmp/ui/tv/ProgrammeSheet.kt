package io.github.hofheinz.prmp.ui.tv

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.ListItem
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.luminance
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.NoMatches
import kotlinx.coroutines.delay

/**
 * A programme's details, from the illustrated TV guide or a search in it:
 * its picture, times, the whole description, and what can be done with it.
 * [p] may have its description cut short; the whole one is fetched.
 */
@OptIn(ExperimentalMaterial3Api::class, ExperimentalLayoutApi::class)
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
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
        }
    }
    val today = dayStart(now)
    val on = p.runsAt(now)
    val faint = MaterialTheme.colorScheme.onSurfaceVariant
    ModalBottomSheet(onDismissRequest = onDismiss, sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)) {
        Column(
            Modifier.widthIn(max = 640.dp).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = 20.dp).padding(bottom = 24.dp),
            verticalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (p.image != null) {
                AsyncImage(
                    model = p.image,
                    contentDescription = null,
                    contentScale = ContentScale.Crop,
                    modifier = Modifier.fillMaxWidth().aspectRatio(16f / 9).clip(MaterialTheme.shapes.large)
                        .background(MaterialTheme.colorScheme.surfaceContainerHighest),
                )
                Spacer(Modifier)
            }
            p.kindOf?.let { KindName(it) }
            Text(p.title, style = MaterialTheme.typography.headlineSmall, fontWeight = FontWeight.Bold, modifier = Modifier.semantics { heading() })
            whole.subtitle?.let { Text(it, style = MaterialTheme.typography.titleMedium) }
            val day = dayStart(p.start)
            Text(
                "${dayLabel(day, today)} · ${clock(p.start)}–${clock(p.stop)} · ${channel.name}",
                style = MaterialTheme.typography.bodyMedium,
            )
            Text(
                listOfNotNull(whole.details(), stringResource(R.string.guide_minutes, ((p.stop - p.start) / 60).toInt())).joinToString(" · "),
                style = MaterialTheme.typography.bodyMedium,
                color = faint,
            )
            if (on) LinearProgressIndicator(progress = { p.progress(now) }, modifier = Modifier.fillMaxWidth().padding(vertical = 4.dp), drawStopIndicator = {})
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp), itemVerticalAlignment = Alignment.CenterVertically) {
                if (on) {
                    Button(onClick = {
                        onWatch()
                        onDismiss()
                    }) {
                        Icon(Icons.Filled.PlayArrow, null)
                        Spacer(Modifier.width(8.dp))
                        Text(stringResource(R.string.tv_guide_watch))
                    }
                }
                if (canRecord && p.stop > now) RecordButton(channel, p, rec, guessed = false, now = now)
                if (mediathek && whole.inMediathek(now)) MediathekButton(whole)
            }
            whole.desc?.let { Text(it, style = MaterialTheme.typography.bodyLarge, modifier = Modifier.padding(top = 4.dp)) }
            whole.access()?.let { Text(it, style = MaterialTheme.typography.bodySmall, color = faint) }
            TextButton(onClick = onChannel) { Text(stringResource(R.string.guide_all_on, channel.name)) }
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

/** What a search in the TV guide found ([query] not blank): programmes to come, on all visible channels. */
@Composable
fun GuideHitList(query: String, channels: List<Channel>, recordings: List<Recording>, now: Long, onProgramme: (Channel, Programme) -> Unit) {
    val repo = LocalContext.current.app.repository
    val found by produceState<Result<List<Programme>>?>(null, query) {
        // Not for every letter typed.
        delay(300)
        value = try {
            Result.success(repo.api?.searchGuide(query)?.programmes.orEmpty())
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            Result.failure(e)
        }
    }
    val byId = channels.associateBy { it.id }
    val today = dayStart(now)
    val result = found
    val list = result?.getOrNull()
    when {
        result == null -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        list == null -> Text(result.exceptionOrNull()?.message.orEmpty(), color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(24.dp))
        list.isEmpty() -> NoMatches()
        else -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize()) {
                items(list, key = { "${it.channel}-${it.start}" }) { p ->
                    val c = p.channel?.let(byId::get) ?: return@items
                    val rec = recordings.of(c.id, p, listOf(p))
                    ListItem(
                        leadingContent = { ChannelLogo(c) },
                        headlineContent = { Text(p.title, maxLines = 2, overflow = TextOverflow.Ellipsis) },
                        supportingContent = {
                            Column {
                                Text("${dayLabel(dayStart(p.start), today)} · ${clock(p.start)} · ${c.name}")
                                p.subtitle?.let { Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                                if (rec != null) RecordingNote(rec)
                            }
                        },
                        trailingContent = p.image?.let { url ->
                            {
                                AsyncImage(
                                    model = url,
                                    contentDescription = null,
                                    contentScale = ContentScale.Crop,
                                    modifier = Modifier.size(96.dp, 54.dp).clip(MaterialTheme.shapes.small)
                                        .background(MaterialTheme.colorScheme.surfaceContainerHighest),
                                )
                            }
                        },
                        modifier = Modifier.clickable { onProgramme(c, p) },
                    )
                }
            }
        }
    }
}
