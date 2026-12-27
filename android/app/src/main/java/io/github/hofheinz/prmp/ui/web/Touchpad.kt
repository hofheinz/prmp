package io.github.hofheinz.prmp.ui.web

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Mouse
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.input.pointer.util.VelocityTracker
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.hypot
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.launch

/**
 * What the touchpad has to send, in order: moves (and scrolling) made one
 * after the other add up until sent, so the pointer keeps up even when
 * requests are slow; a click waits for the moves before it, and moves made
 * after it wait for the click.
 *
 * Producer: the touchpad's gestures ([move], [scroll], [button], [show]);
 * consumer: the sender loop of [WebRemote], woken by [wake] and draining
 * with [take]. Not thread-safe: both run on the main thread. Moves are in
 * page widths, scrolling in page pixels (see [ApiClient.webPad]).
 */
internal class PadSender {
    private sealed interface Item
    private class Move(var x: Float, var y: Float) : Item
    private class Scroll(var x: Float, var y: Float) : Item
    private class Press(val button: PadButton) : Item

    private val items = ArrayDeque<Item>()
    /** Signalled whenever something was added; conflated, so the consumer drains with [take]. */
    val wake = Channel<Unit>(Channel.CONFLATED)

    /** Show the pointer where it is (a finger touched the pad). */
    fun show() = move(0f, 0f)

    /** Move the pointer by [dx], [dy] page widths (added to a move not sent yet). */
    fun move(dx: Float, dy: Float) {
        val last = items.lastOrNull()
        if (last is Move) {
            last.x += dx
            last.y += dy
        } else {
            items.addLast(Move(dx, dy))
        }
        wake.trySend(Unit)
    }

    /** Scroll by [dx], [dy] page pixels (added to scrolling not sent yet). */
    fun scroll(dx: Float, dy: Float) {
        val last = items.lastOrNull()
        if (last is Scroll) {
            last.x += dx
            last.y += dy
        } else {
            items.addLast(Scroll(dx, dy))
        }
        wake.trySend(Unit)
    }

    /** A click, or the button pressed or released (a drag in between). */
    fun button(b: PadButton) {
        items.addLast(Press(b))
        wake.trySend(Unit)
    }

    /** The next input (JSON for web/pad), or null when all is sent. */
    fun take(): PadStep? = when (val i = items.removeFirstOrNull()) {
        null -> null
        is Move -> PadStep(false, """{"move":[${i.x},${i.y}]}""")
        is Scroll -> PadStep(false, """{"scroll":[${i.x},${i.y}]}""")
        is Press -> when (i.button) {
            PadButton.CLICK -> PadStep(true, """{"click":true}""")
            PadButton.DOWN -> PadStep(false, """{"button":true}""")
            PadButton.UP -> PadStep(true, """{"button":false}""")
        }
    }
}

/**
 * One input of the touchpad, as the JSON text sent on the stream; [click]:
 * one that may land in a text field (the player answers with its kind).
 * Only tests read [click]; the player decides itself what it answers.
 */
internal data class PadStep(val click: Boolean, val json: String)

/** A click (`{"click":true}`), or the button pressed (`{"button":true}`) or released (`false`). */
internal enum class PadButton { CLICK, DOWN, UP }

/**
 * Pointer speed: a slow stroke across the pad moves the pointer [PAD_SLOW]
 * widths of the page; faster strokes up to [PAD_FAST] times as far (as a
 * mouse speeds up).
 */
private const val PAD_SLOW = 0.6f
private const val PAD_FAST = 3.5f

/** Pixels of the page scrolled per dp of two fingers moving. */
private const val PAD_SCROLL = 3f

/**
 * The pointer's gain for a move of [dp] dp in [ms] milliseconds on a pad
 * [padDp] dp across (taken as at least 100): page widths per dp moved.
 * Slow moves (up to 0.15 dp/ms) give [PAD_SLOW] page widths per pad width,
 * fast ones (from 1.35 dp/ms) [PAD_FAST] times that, linear in between.
 */
internal fun padGain(dp: Float, ms: Long, padDp: Float): Float {
    val speed = abs(dp) / ms.coerceAtLeast(1)  // dp per ms
    val fast = ((speed - 0.15f) / 1.2f).coerceIn(0f, 1f)
    return PAD_SLOW / padDp.coerceAtLeast(100f) * (1f + (PAD_FAST - 1f) * fast)
}

/** The slowest flick (dp per second) that scrolls on. */
private const val FLICK_MIN = 300f

/** How fast scrolling after a flick slows down (per second). */
private const val FLICK_FRICTION = 3f

/**
 * Scroll on from ([vx], [vy]) page pixels per second, slowing down
 * frame by frame, until slow (or cancelled by a touch).
 */
private suspend fun flingScroll(pad: PadSender, vx: Float, vy: Float) {
    var x = vx
    var y = vy
    var last = withFrameNanos { it }
    while (hypot(x, y) > 40f) {
        val now = withFrameNanos { it }
        val dt = (now - last) / 1e9f
        last = now
        pad.scroll(x * dt, y * dt)
        val slow = exp(-FLICK_FRICTION * dt)
        x *= slow
        y *= slow
    }
}

/**
 * The touchpad surface: one finger moves (after the touch slop), a tap
 * clicks, a long press holds the button until the finger lifts, two
 * fingers scroll (a flick scrolls on). Feeds [pad]; every touch first
 * shows the pointer and stops a flick still scrolling.
 */
@Composable
internal fun Touchpad(pad: PadSender, modifier: Modifier) {
    val haptics = LocalHapticFeedback.current
    val density = LocalDensity.current.density
    val scope = rememberCoroutineScope()
    // Scrolling that goes on after a flick, until the pad is touched again.
    val fling = remember { arrayOfNulls<Job>(1) }
    Surface(
        modifier = modifier.pointerInput(pad) {
            val slop = viewConfiguration.touchSlop
            val longPress = viewConfiguration.longPressTimeoutMillis
            awaitEachGesture {
                val first = awaitFirstDown(requireUnconsumed = false)
                fling[0]?.cancel()
                pad.show()
                val holdAt = first.uptimeMillis + longPress
                var now = first.uptimeMillis
                val padDp = size.width / density
                var moved = false
                var held = false
                var fingers = 1
                var travel = 0f
                // Where two fingers have taken the page so far, for the speed
                // of a flick.
                val flick = VelocityTracker()
                var swept = Offset.Zero
                while (true) {
                    // One finger resting long enough: hold the button.
                    val waiting = !moved && !held && fingers == 1
                    val ev = if (waiting) {
                        withTimeoutOrNull((holdAt - now).coerceAtLeast(1)) { awaitPointerEvent() }
                    } else {
                        awaitPointerEvent()
                    }
                    if (ev == null) {
                        held = true
                        haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                        pad.button(PadButton.DOWN)
                        continue
                    }
                    now = ev.changes.maxOf { it.uptimeMillis }
                    val down = ev.changes.filter { it.pressed }
                    if (down.isEmpty()) break
                    fingers = maxOf(fingers, down.size)
                    if (down.size >= 2 && !held) {
                        // Two fingers: scroll (the page follows the fingers).
                        val dx = down.map { it.positionChange().x }.average().toFloat() / density
                        val dy = down.map { it.positionChange().y }.average().toFloat() / density
                        travel += hypot(dx, dy) * density
                        if (travel > slop) moved = true
                        if (moved) pad.scroll(-dx * PAD_SCROLL, -dy * PAD_SCROLL)
                        swept += Offset(dx, dy)
                        flick.addPosition(now, swept)
                    } else if (fingers == 1 || held) {
                        val c = down.first()
                        val d = c.positionChange()
                        travel += d.getDistance()
                        if (travel > slop) moved = true
                        if (moved) {
                            val ms = c.uptimeMillis - c.previousUptimeMillis
                            val dpX = d.x / density
                            val dpY = d.y / density
                            val g = padGain(hypot(dpX, dpY), ms, padDp)
                            pad.move(dpX * g, dpY * g)
                        }
                    }
                    ev.changes.forEach { it.consume() }
                }
                when {
                    held -> pad.button(PadButton.UP)
                    !moved && fingers == 1 -> pad.button(PadButton.CLICK)
                    moved && fingers >= 2 -> {
                        // A flick: the page scrolls on, slowing down.
                        val v = flick.calculateVelocity()  // dp per second
                        if (hypot(v.x, v.y) > FLICK_MIN) {
                            fling[0] = scope.launch { flingScroll(pad, -v.x * PAD_SCROLL, -v.y * PAD_SCROLL) }
                        }
                    }
                }
            }
        },
        shape = MaterialTheme.shapes.large,
        color = MaterialTheme.colorScheme.surfaceVariant,
    ) {
        Box(contentAlignment = Alignment.Center) {
            Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.padding(24.dp)) {
                Icon(Icons.Filled.Mouse, null, Modifier.size(40.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
                Spacer(Modifier.height(12.dp))
                Text(
                    stringResource(R.string.web_pad_hint),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                    textAlign = TextAlign.Center,
                )
            }
        }
    }
}
