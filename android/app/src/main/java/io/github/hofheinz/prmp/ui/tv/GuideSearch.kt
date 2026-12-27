package io.github.hofheinz.prmp.ui.tv

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ListItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Channel
import io.github.hofheinz.prmp.api.Programme
import io.github.hofheinz.prmp.api.Recording
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Lookup
import io.github.hofheinz.prmp.ui.clock
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.Loading
import io.github.hofheinz.prmp.ui.components.NoMatches
import io.github.hofheinz.prmp.ui.components.ScrollList
import io.github.hofheinz.prmp.ui.components.SectionTitle
import io.github.hofheinz.prmp.ui.components.searchFold
import io.github.hofheinz.prmp.ui.components.searchWords
import io.github.hofheinz.prmp.ui.dayLabel
import io.github.hofheinz.prmp.ui.dayStart

/** A programme a search found, with its channel; [passage]: where its description has the words, if only that has them. */
data class GuideHit(val channel: Channel, val programme: Programme, val passage: String?)

/** What a search in the TV guide found: [hits], null until they are there, or [error]; then [retry] asks again. */
class GuideFound(val hits: List<GuideHit>?, val error: String?, val retry: () -> Unit)

/** Looks for [query] (blank: nothing) in the programmes to come of [channels]. */
@Composable
fun rememberGuideSearch(query: String, channels: List<Channel>): GuideFound {
    val repo = LocalContext.current.app.repository
    val scope = rememberCoroutineScope()
    val lookup = remember { Lookup<String, List<Programme>>(repo, scope) { searchGuide(it).programmes } }
    LaunchedEffect(query) { lookup.find(query.ifBlank { null }, wait = 300) }
    val found by lookup.state.collectAsStateWithLifecycle()
    return remember(found, channels) {
        val byId = channels.associateBy { it.id }
        val words = searchWords(found.query.orEmpty())
        val hits = found.result?.mapNotNull { p ->
            val c = p.channel?.let(byId::get) ?: return@mapNotNull null
            GuideHit(c, p, if (p.inText) p.desc?.let { passage(it, words) } else null)
        }
        GuideFound(hits?.distinctBy(GuideHit::key), found.error, lookup::retry)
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

/** What a search for [query] found in the TV guide of [channels]. */
@Composable
fun GuideHitList(query: String, channels: List<Channel>, recordings: List<Recording>, now: Long, onProgramme: (Channel, Programme) -> Unit) {
    val found = rememberGuideSearch(query, channels)
    val today = dayStart(now)
    ContentColumn { ScrollList { guideHits(found, recordings, today, onProgramme) } }
}

/** The rows of [found]: first by title and the like, then by description. */
fun LazyListScope.guideHits(found: GuideFound, recordings: List<Recording>, today: Long, onProgramme: (Channel, Programme) -> Unit) {
    val hits = found.hits
    when {
        found.error != null -> item(key = "failed") { LoadError(found.error, found.retry) }
        hits == null -> item(key = "waiting") { Loading() }
        hits.isEmpty() -> item(key = "nothing") { NoMatches() }
        else -> {
            val (inText, inTitle) = hits.partition { it.programme.inText }
            items(inTitle, key = GuideHit::key) { HitRow(it, recordings, today, onProgramme) }
            if (inText.isNotEmpty()) {
                item(key = "in text") { SectionTitle(stringResource(R.string.guide_search_in_text)) }
                items(inText, key = GuideHit::key) { HitRow(it, recordings, today, onProgramme) }
            }
        }
    }
}

private fun GuideHit.key(): String = "${channel.id}-${programme.start}"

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
