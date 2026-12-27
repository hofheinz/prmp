package io.github.hofheinz.prmp.ui.lyrics

import android.app.Application
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.spring
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.scrollBy
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Track
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Animations
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.Lrc
import io.github.hofheinz.prmp.data.LyricLine
import io.github.hofheinz.prmp.data.LyricsData
import io.github.hofheinz.prmp.data.LyricsMissing
import io.github.hofheinz.prmp.data.LyricsResult
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.components.ContentColumn
import io.github.hofheinz.prmp.ui.components.EmptyText
import io.github.hofheinz.prmp.ui.components.LoadBox
import io.github.hofheinz.prmp.ui.components.LoadError
import io.github.hofheinz.prmp.ui.components.rememberPosition
import io.github.hofheinz.prmp.ui.theme.LocalAnimations
import io.github.hofheinz.prmp.ui.theme.motion
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** A lookup's result and its lines, if they are timed. */
data class LyricsUi(val result: LyricsResult, val lines: List<LyricLine> = emptyList())

/** Finds the lyrics of the route's track [id]; reads them again when they change on any device. */
class LyricsViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val app = application.app
    val id: Long = handle["id"] ?: 0L
    private val _track = MutableStateFlow<Track?>(null)
    val track: StateFlow<Track?> = _track.asStateFlow()

    /** The next lookup asks online again, whatever the player has. */
    private var again = false
    val lyrics: Loader<LyricsUi> = Loader(app.repository, viewModelScope) {
        val t = _track.value ?: track(id).track.also { _track.value = it }
        val r = app.lyrics.get(this, t, again)
        again = false
        LyricsUi(r, (r as? LyricsResult.Found)?.data?.takeIf { it.synced }?.text?.let(Lrc::parse).orEmpty())
    }

    init {
        lyrics.load()
        // Looked up or edited on another device (or by this one).
        viewModelScope.launch {
            app.repository.lyricsChanged.collect { t -> if ((t == null || t == id) && !again) lyrics.load() }
        }
    }

    fun searchAgain() {
        again = true
        lyrics.clear()
        lyrics.load()
    }
}

private fun sourceLabel(source: String): Int = when (source) {
    "file" -> R.string.lyrics_source_file
    "tag" -> R.string.lyrics_source_tag
    "lrclib" -> R.string.lyrics_source_lrclib
    else -> R.string.lyrics_source_other
}

/** Lyrics of one track; synced lyrics follow playback when it is the current track. */
@Composable
fun LyricsScreen(onBack: () -> Unit) {
    val vm: LyricsViewModel = viewModel()
    val state by vm.lyrics.state.collectAsStateWithLifecycle()
    val track by vm.track.collectAsStateWithLifecycle()
    val prefs by LocalContext.current.app.settings.state.collectAsStateWithLifecycle()

    Column(Modifier.fillMaxSize()) {
        AppBar(track?.title ?: stringResource(R.string.action_lyrics), onBack, help = "lyrics", subtitle = track?.artist) {
            if (prefs.onlineLyrics && state.value != null) {
                IconButton(onClick = vm::searchAgain) { Icon(Icons.Filled.Refresh, stringResource(R.string.lyrics_search_again)) }
            }
        }
        ContentColumn {
            LoadBox(state, vm.lyrics::retry) { l ->
                when (val r = l.result) {
                    is LyricsResult.Missing -> when (r.why) {
                        LyricsMissing.NOT_FOUND -> EmptyText(stringResource(R.string.lyrics_not_found))
                        LyricsMissing.ONLINE_OFF -> EmptyText(stringResource(R.string.lyrics_none_local))
                        LyricsMissing.OFFLINE_ERROR -> LoadError(stringResource(R.string.lyrics_error, r.detail.orEmpty()), vm::searchAgain)
                    }
                    is LyricsResult.Found -> {
                        val d = r.data
                        when {
                            d.instrumental && d.text == null -> EmptyText(stringResource(R.string.lyrics_instrumental))
                            l.lines.isNotEmpty() -> Synced(vm.id, l.lines, d)
                            else -> Plain(if (d.synced) Lrc.plain(d.text.orEmpty()) else d.text.orEmpty(), d)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun Attribution(d: LyricsData) {
    Text(
        stringResource(sourceLabel(d.source)),
        style = MaterialTheme.typography.bodySmall,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
        modifier = Modifier.fillMaxWidth().padding(vertical = 24.dp),
    )
}

@Composable
private fun Plain(text: String, d: LyricsData) {
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp)) {
        SelectionContainer {
            Text(text, style = MaterialTheme.typography.bodyLarge.copy(lineHeight = MaterialTheme.typography.bodyLarge.lineHeight * 1.3f))
        }
        Attribution(d)
    }
}

/** The timed [lines] of [track]: the one sung now is marked, a tap on one goes there. */
@Composable
private fun Synced(track: Long, lines: List<LyricLine>, d: LyricsData) {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val position by rememberPosition(snap)
    val isCurrent = snap?.status?.current?.track?.id == track
    val current = if (isCurrent) Lrc.current(lines, position) else -1
    val list = rememberLazyListState()
    val dragged by list.interactionSource.collectIsDraggedAsState()
    var userScrolledAt by remember { mutableLongStateOf(0L) }
    LaunchedEffect(dragged) { if (dragged) userScrolledAt = System.currentTimeMillis() }

    // Keep the current line about a third from the top, unless the user
    // scrolled in the last few seconds.
    val glide = LocalAnimations.current != Animations.OFF
    LaunchedEffect(current) {
        if (current < 0 || System.currentTimeMillis() - userScrolledAt < 4000) return@LaunchedEffect
        val info = list.layoutInfo
        val item = info.visibleItemsInfo.firstOrNull { it.index == current }
        if (item != null) {
            val target = (info.viewportEndOffset - info.viewportStartOffset) / 3
            val by = (item.offset - target).toFloat()
            if (glide) list.animateScrollBy(by) else list.scrollBy(by)
        } else {
            list.scrollToItem(maxOf(0, current - 2))
        }
    }
    LazyColumn(Modifier.fillMaxSize(), state = list, contentPadding = PaddingValues(horizontal = 12.dp, vertical = 48.dp)) {
        itemsIndexed(lines) { i, l ->
            val active = i == current
            val color by animateColorAsState(
                when {
                    active -> MaterialTheme.colorScheme.primary
                    i < current -> MaterialTheme.colorScheme.onSurfaceVariant
                    else -> MaterialTheme.colorScheme.onSurface
                },
                motion(spring()),
                label = "line",
            )
            val bar = MaterialTheme.colorScheme.primary
            Text(
                l.text.ifEmpty { "♪" },
                style = MaterialTheme.typography.titleLarge,
                fontWeight = if (active) FontWeight.Bold else FontWeight.Normal,
                color = color,
                modifier = Modifier.fillMaxWidth()
                    .semantics { if (isCurrent) selected = active }
                    .clickable(enabled = isCurrent) {
                        userScrolledAt = 0L
                        repo.command { seek(l.timeMs) }
                    }
                    // A bar beside the line sung now.
                    .drawBehind { if (active) drawRect(bar, size = Size(4.dp.toPx(), size.height)) }
                    .padding(horizontal = 12.dp, vertical = 10.dp),
            )
        }
        item { Attribution(d) }
    }
}
