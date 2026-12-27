package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import io.github.hofheinz.prmp.ui.formatDuration
import kotlin.math.abs
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.conflate

/** How often a value sent while it is dragged goes out, at most. */
private const val LIVE_MS = 150L

/** How long a value stays shown that the player has not confirmed. */
private const val WAIT_MS = 2_000L

/**
 * A slider for a [value] kept on the player. It shows where the finger
 * holds it, whatever the player reports meanwhile, and after that until the
 * player has the new value (or two seconds have passed). [onChange] gets
 * the value when the finger is lifted, with [live] also on the way there.
 * [label] is drawn above it, of the value shown; [name] is for TalkBack.
 */
@Composable
fun LiveSlider(
    value: Float,
    onChange: (Float) -> Unit,
    modifier: Modifier = Modifier,
    range: ClosedFloatingPointRange<Float> = 0f..1f,
    steps: Int = 0,
    enabled: Boolean = true,
    live: Boolean = false,
    name: String? = null,
    label: (@Composable (Float) -> Unit)? = null,
) {
    var held by remember { mutableStateOf<Float?>(null) }
    var dragging by remember { mutableStateOf(false) }
    val send by rememberUpdatedState(onChange)
    val near = (range.endInclusive - range.start) / 500
    LaunchedEffect(held, dragging, value) {
        val h = held
        if (dragging || h == null) return@LaunchedEffect
        if (abs(value - h) > near) delay(WAIT_MS)
        held = null
    }
    if (live) {
        LaunchedEffect(Unit) {
            snapshotFlow { held.takeIf { dragging } }.conflate().collect {
                if (it != null) send(it)
                delay(LIVE_MS)
            }
        }
    }
    val shown = (held ?: value).coerceIn(range)
    Column(modifier) {
        label?.invoke(shown)
        Slider(
            value = shown,
            onValueChange = {
                dragging = true
                held = it
            },
            onValueChangeFinished = {
                dragging = false
                held?.let(send)
            },
            valueRange = range,
            steps = steps,
            enabled = enabled,
            modifier = if (name == null) Modifier else Modifier.semantics { contentDescription = name },
        )
    }
}

/**
 * Where to go to in what plays: the place asked for last counts until the
 * player has got there, so quick skips add up and the bar does not jump
 * back in between.
 */
@Stable
class SeekState internal constructor() {
    /** The place asked for (ms), until the player reports it. */
    internal var target by mutableStateOf<Long?>(null)

    /** Where the finger holds the bar, as a part of the whole. */
    internal var held by mutableStateOf<Float?>(null)
    internal var position: () -> Long = { 0 }
    internal var duration = 0L
    internal var onSeek: (Long) -> Unit = {}

    /** The place shown, in ms. */
    val shown: Long get() = held?.let { (it * duration).toLong() } ?: target ?: position()

    fun to(ms: Long) {
        val at = if (duration > 0) ms.coerceIn(0, duration) else ms.coerceAtLeast(0)
        target = at
        onSeek(at)
    }

    /** Forward, or (negative) back, by [ms]. */
    fun by(ms: Long) = to((target ?: position()) + ms)
}

/** A [SeekState] for what is identified by [key]; another one starts afresh. */
@Composable
fun rememberSeek(key: Any?, position: () -> Long, duration: Long, onSeek: (Long) -> Unit): SeekState {
    val state = remember(key) { SeekState() }
    state.position = position
    state.duration = duration
    state.onSeek = onSeek
    LaunchedEffect(state) {
        snapshotFlow { state.target }.collectLatest { t ->
            if (t == null) return@collectLatest
            // A place found by the player is one of the picture's own, a
            // little beside the one asked for.
            val until = System.nanoTime() + WAIT_MS * 1_000_000
            while (System.nanoTime() < until && abs(state.position() - t) > 1_500) delay(100)
            state.target = null
        }
    }
    return state
}

/** How far what plays has got: a bar to set it, with the time now and the whole length below. */
@Composable
fun SeekBar(seek: SeekState, enabled: Boolean, modifier: Modifier = Modifier) {
    val duration = seek.duration
    Column(modifier) {
        val shown = seek.shown
        Slider(
            value = if (duration > 0) (shown.toFloat() / duration).coerceIn(0f, 1f) else 0f,
            onValueChange = { seek.held = it },
            onValueChangeFinished = {
                seek.held?.let { seek.to((it * duration).toLong()) }
                seek.held = null
            },
            enabled = enabled && duration > 0,
            modifier = Modifier.fillMaxWidth(),
        )
        Row(Modifier.fillMaxWidth()) {
            Text(formatDuration(shown), style = MaterialTheme.typography.labelMedium)
            Spacer(Modifier.weight(1f))
            Text(formatDuration(duration.takeIf { it > 0 }), style = MaterialTheme.typography.labelMedium)
        }
    }
}
