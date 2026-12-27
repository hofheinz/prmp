package io.github.hofheinz.prmp.ui.tv

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.searchFold
import io.github.hofheinz.prmp.ui.components.searchWords
import kotlinx.coroutines.delay

/** A programme a search found, with its channel; [passage]: where its description has the words, if only that has them. */
data class GuideHit(val channel: Channel, val programme: Programme, val passage: String?)

/** How far a search in the TV guide is. */
sealed interface GuideFound {
    data object Waiting : GuideFound
    data class Failed(val message: String) : GuideFound
    data class Hits(val list: List<GuideHit>) : GuideFound
}

/** Looks for [query] (blank: nothing) in the programmes to come of [channels]. */
@Composable
fun rememberGuideSearch(query: String, channels: List<Channel>): State<GuideFound> {
    val repo = LocalContext.current.app.repository
    return produceState<GuideFound>(GuideFound.Waiting, query, channels) {
        if (query.isBlank()) return@produceState
        // Not for every letter typed.
        delay(300)
        value = try {
            val byId = channels.associateBy { it.id }
            val words = searchWords(query)
            val found = repo.api?.searchGuide(query)?.programmes.orEmpty()
            GuideFound.Hits(
                found.mapNotNull { p ->
                    val c = p.channel?.let(byId::get) ?: return@mapNotNull null
                    GuideHit(c, p, if (p.inText) p.desc?.let { passage(it, words) } else null)
                }.distinctBy { it.channel.id to it.programme.start },
            )
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            GuideFound.Failed(e.message ?: e.toString())
        }
    }
}

/** [text] from shortly before the first word that has one of [words] (folded); null if none has. */
fun passage(text: String, words: List<String>, before: Int = 5): String? {
    val tokens = text.split(Regex("\\s+")).filter { it.isNotEmpty() }
    val at = tokens.indexOfFirst { t -> searchFold(t).let { f -> words.any(f::contains) } }
    if (at < 0) return null
    val from = if (at <= before) 0 else at - before
    return (if (from > 0) "… " else "") + tokens.drop(from).joinToString(" ")
}

/** What a search in the TV guide found: programmes to come, on all visible channels. */
@Composable
fun GuideHitList(query: String, channels: List<Channel>, recordings: List<Recording>, now: Long, onProgramme: (Channel, Programme) -> Unit) {
    val found = rememberGuideSearch(query, channels).value
    val today = remember(now) { dayStart(now) }
    when {
        found is GuideFound.Waiting -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        found is GuideFound.Hits && found.list.isEmpty() -> NoMatches()
        else -> Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            LazyColumn(Modifier.widthIn(max = 760.dp).fillMaxSize()) { guideHits(found, recordings, today, onProgramme) }
        }
    }
}

/** The rows of [found]: first by title and the like, then by description. */
fun LazyListScope.guideHits(found: GuideFound, recordings: List<Recording>, today: Long, onProgramme: (Channel, Programme) -> Unit) {
    when (found) {
        GuideFound.Waiting -> item(key = "waiting") {
            Box(Modifier.fillMaxWidth().padding(24.dp), contentAlignment = Alignment.Center) { CircularProgressIndicator() }
        }
        is GuideFound.Failed -> item(key = "failed") {
            Text(found.message, color = MaterialTheme.colorScheme.error, modifier = Modifier.padding(24.dp))
        }
        is GuideFound.Hits -> {
            val (inText, inTitle) = found.list.partition { it.programme.inText }
            items(inTitle, key = GuideHit::key) { HitRow(it, recordings, today, onProgramme) }
            if (inText.isNotEmpty()) {
                item(key = "in text") { HitsHeading(stringResource(R.string.guide_search_in_text)) }
                items(inText, key = GuideHit::key) { HitRow(it, recordings, today, onProgramme) }
            }
        }
    }
}

private fun GuideHit.key(): String = "${channel.id}-${programme.start}"

/** The heading of a part of the search results. */
@Composable
fun HitsHeading(text: String) {
    Text(
        text,
        style = MaterialTheme.typography.titleSmall,
        color = MaterialTheme.colorScheme.primary,
        modifier = Modifier.fillMaxWidth().padding(PaddingValues(start = 16.dp, end = 16.dp, top = 20.dp, bottom = 4.dp)).semantics { heading() },
    )
}

@Composable
private fun HitRow(hit: GuideHit, recordings: List<Recording>, today: Long, onProgramme: (Channel, Programme) -> Unit) {
    val (c, p) = hit
    val rec = recordings.of(c.id, p, listOf(p))
    ListItem(
        leadingContent = { ChannelLogo(c) },
        headlineContent = { Text(p.title, fontWeight = FontWeight.Medium, maxLines = 2, overflow = TextOverflow.Ellipsis) },
        supportingContent = {
            Column {
                Text("${dayLabel(dayStart(p.start), today)} · ${clock(p.start)} · ${c.name}")
                p.subtitle?.let { Text(it, maxLines = 1, overflow = TextOverflow.Ellipsis) }
                hit.passage?.let { Text(it, maxLines = 2, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodySmall) }
                if (rec != null) RecordingNote(rec)
            }
        },
        trailingContent = p.image?.let {
            {
                GuidePicture(
                    p,
                    MaterialTheme.shapes.small,
                    MaterialTheme.colorScheme.surfaceContainerHighest,
                    Modifier.size(96.dp, 54.dp),
                )
            }
        },
        modifier = Modifier.clickable { onProgramme(c, p) },
    )
}
