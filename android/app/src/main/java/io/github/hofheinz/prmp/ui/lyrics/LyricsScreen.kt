package io.github.hofheinz.prmp.ui.lyrics

import androidx.compose.animation.core.spring
import io.github.hofheinz.prmp.ui.components.AppBar
import io.github.hofheinz.prmp.ui.theme.motion
import android.app.Application
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.animateScrollBy
import androidx.compose.foundation.gestures.scrollBy
import io.github.hofheinz.prmp.data.Animations
import io.github.hofheinz.prmp.ui.theme.LocalAnimations
import androidx.compose.foundation.interaction.collectIsDraggedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ArrowBack
import androidx.compose.material.icons.filled.Refresh
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.compose.viewModel
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.api.Track
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Lrc
import io.github.hofheinz.prmp.data.LyricLine
import io.github.hofheinz.prmp.data.LyricsData
import io.github.hofheinz.prmp.data.LyricsMissing
import io.github.hofheinz.prmp.data.LyricsResult
import io.github.hofheinz.prmp.ui.components.rememberPosition
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/** The lyrics screen: the track, the lookup's result and its lines (timed if synced). */
data class LyricsUi(
    val track: Track? = null,
    val result: LyricsResult? = null,
    val lines: List<LyricLine> = emptyList(),
    val loading: Boolean = true,
    val error: String? = null,
)

/** Finds the lyrics of the route's track [id]; reads them again when they change on any device. */
class LyricsViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val app = application.app
    val id: Long = handle["id"] ?: 0L
    private val _state = MutableStateFlow(LyricsUi())
    val state: StateFlow<LyricsUi> = _state.asStateFlow()

    init {
        load(refresh = false)
        // Looked up or edited on another device (or by this one): read again.
        viewModelScope.launch {
            app.repository.lyricsChanged.collect { t -> if ((t == null || t == id) && !_state.value.loading) load(refresh = false) }
        }
    }

    fun load(refresh: Boolean) {
        _state.value = _state.value.copy(loading = true, error = null)
        viewModelScope.launch {
            try {
                val t = _state.value.track ?: app.repository.api!!.track(id).track
                _state.value = _state.value.copy(track = t)
                val r = app.lyrics.get(t, refresh)
                val lines = (r as? LyricsResult.Found)?.data?.takeIf { it.synced && it.text != null }?.let { Lrc.parse(it.text!!) }.orEmpty()
                _state.value = _state.value.copy(result = r, lines = lines, loading = false)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.value = _state.value.copy(loading = false, error = e.message ?: e.toString())
            }
        }
    }
}

private fun sourceLabel(source: String): Int = when (source) {
    "file" -> R.string.lyrics_source_file
    "tag" -> R.string.lyrics_source_tag
    "lrclib" -> R.string.lyrics_source_lrclib
    else -> R.string.lyrics_source_other
}

/** Lyrics of one track; synced lyrics follow playback when it is the current track. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LyricsScreen(onBack: () -> Unit) {
    val vm: LyricsViewModel = viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val ctx = LocalContext.current
    val prefs by ctx.app.settings.state.collectAsStateWithLifecycle()
    val t = state.track

    Column(Modifier.fillMaxSize()) {
        AppBar(
            title = {
                Column {
                    Text(t?.title ?: stringResource(R.string.action_lyrics), maxLines = 1, overflow = TextOverflow.Ellipsis)
                    if (t != null) Text(t.artist, style = MaterialTheme.typography.bodySmall, maxLines = 1, overflow = TextOverflow.Ellipsis)
                }
            },
            navigationIcon = { IconButton(onClick = onBack) { Icon(Icons.AutoMirrored.Filled.ArrowBack, stringResource(R.string.action_back)) } },
            actions = {
                HelpAction("lyrics")
                if (prefs.onlineLyrics && !state.loading) {
                    IconButton(onClick = { vm.load(refresh = true) }) { Icon(Icons.Filled.Refresh, stringResource(R.string.lyrics_search_again)) }
                }
            },
        )
        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.TopCenter) {
            val r = state.result
            when {
                state.loading -> CircularProgressIndicator(Modifier.padding(32.dp))
                state.error != null -> Message(state.error.orEmpty()) { Button(onClick = { vm.load(false) }) { Text(stringResource(R.string.action_retry)) } }
                r is LyricsResult.Missing -> Message(
                    when (r.why) {
                        LyricsMissing.NOT_FOUND -> stringResource(R.string.lyrics_not_found)
                        LyricsMissing.ONLINE_OFF -> stringResource(R.string.lyrics_none_local)
                        LyricsMissing.OFFLINE_ERROR -> stringResource(R.string.lyrics_error, r.detail.orEmpty())
                    },
                ) {
                    if (r.why == LyricsMissing.OFFLINE_ERROR) Button(onClick = { vm.load(true) }) { Text(stringResource(R.string.action_retry)) }
                }
                r is LyricsResult.Found -> {
                    val d = r.data
                    when {
                        d.instrumental && d.text == null -> Message(stringResource(R.string.lyrics_instrumental)) {}
                        state.lines.isNotEmpty() && t != null -> Synced(t, state.lines, d)
                        else -> Plain(if (d.synced) Lrc.plain(d.text.orEmpty()) else d.text.orEmpty(), d)
                    }
                }
            }
        }
    }
}

@Composable
private fun Message(text: String, action: @Composable () -> Unit) {
    Column(
        Modifier.widthIn(max = 560.dp).padding(32.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Text(text, textAlign = TextAlign.Center, style = MaterialTheme.typography.bodyLarge)
        action()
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
    Column(Modifier.widthIn(max = 720.dp).fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp)) {
        SelectionContainer {
            Text(text, style = MaterialTheme.typography.bodyLarge.copy(lineHeight = MaterialTheme.typography.bodyLarge.lineHeight * 1.3f))
        }
        Attribution(d)
    }
}

@Composable
private fun Synced(t: Track, lines: List<LyricLine>, d: LyricsData) {
    val repo = LocalContext.current.app.repository
    val snap by repo.status.collectAsStateWithLifecycle()
    val position = rememberPosition(snap)
    val isCurrent = snap?.status?.current?.track?.id == t.id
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
    LazyColumn(
        Modifier.widthIn(max = 720.dp).fillMaxSize(),
        state = list,
        contentPadding = PaddingValues(horizontal = 24.dp, vertical = 48.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        itemsIndexed(lines) { i, l ->
            val active = i == current
            val color by animateColorAsState(
                when {
                    active -> MaterialTheme.colorScheme.primary
                    current >= 0 && i < current -> MaterialTheme.colorScheme.onSurfaceVariant
                    else -> MaterialTheme.colorScheme.onSurface
                },
                motion(spring()),
                label = "line",
            )
            Text(
                l.text.ifEmpty { "♪" },
                style = MaterialTheme.typography.titleLarge,
                fontWeight = if (active) FontWeight.Bold else FontWeight.Normal,
                color = color,
                modifier = Modifier.fillMaxWidth().clickable(enabled = isCurrent) {
                    userScrolledAt = 0L
                    repo.command { seek(l.timeMs) }
                },
            )
        }
        item { Attribution(d) }
    }
}
