package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.spring
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListLayoutInfo
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import io.github.hofheinz.prmp.data.Animations
import io.github.hofheinz.prmp.ui.theme.LocalAnimations
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.input.pointer.AwaitPointerEventScope
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.ui.input.pointer.PointerId
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChangeIgnoreConsumed
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex

/**
 * Drag-to-reorder for a LazyColumn: long-press an item, then drag it.
 *
 * The caller keeps a local copy of the list; [onSwap] moves an item in that
 * copy while dragging (key of the dragged item and of the one whose place it
 * takes, not necessarily a neighbour), and [onDrop] is called once at the
 * end with the dragged key, so the change can be sent in one request.
 *
 * The dragged item follows the finger: its wanted top ([top], in viewport
 * pixels) is kept here, and it is drawn shifted by the difference to where
 * the list has laid it out. After a swap, nothing more is swapped until the
 * list has laid out the new order, so a quick drag neither swaps back and
 * forth nor skips items.
 */
@Stable
class ReorderState internal constructor(val list: LazyListState) {
    /** The key of the item being dragged, null while none. */
    var dragged by mutableStateOf<Any?>(null)
        private set
    private var top by mutableFloatStateOf(0f)
    private var swappedIn: LazyListLayoutInfo? = null

    internal var onSwap: (Any, Any) -> Unit = { _, _ -> }
    internal var onDrop: (Any) -> Unit = {}

    /** How far the item with [key] is drawn from its place in the list. */
    fun offsetOf(key: Any): Float {
        if (dragged != key) return 0f
        val cur = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == key } ?: return 0f
        return top - cur.offset
    }

    internal fun start(key: Any) {
        val cur = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key == key } ?: return
        dragged = key
        top = cur.offset.toFloat()
        swappedIn = null
    }

    internal fun drag(dy: Float) {
        val key = dragged ?: return
        top += dy
        val info = list.layoutInfo
        val cur = info.visibleItemsInfo.firstOrNull { it.key == key } ?: return
        if (info !== swappedIn) {
            val mid = top + cur.size / 2f
            val target = info.visibleItemsInfo.firstOrNull {
                it.key != key && it.contentType == cur.contentType && mid >= it.offset && mid < it.offset + it.size
            }
            // Past the middle of the item in the way (not just its edge).
            val past = target != null && if (target.index > cur.index) {
                top + cur.size > target.offset + target.size / 2f
            } else {
                top < target.offset + target.size / 2f
            }
            if (target != null && past) {
                // The list keeps its first visible item in place: when that
                // one moves, hold the scroll position instead. Requested for
                // the next layout pass itself (not a frame later, which made
                // the list jump for a moment).
                val first = list.firstVisibleItemIndex
                val firstOffset = list.firstVisibleItemScrollOffset
                swappedIn = info
                onSwap(key, target.key)
                if (cur.index == first || target.index == first) {
                    list.requestScrollToItem(first, firstOffset)
                }
            }
        }
        // Scroll when the item is dragged to the edge of the list.
        val edge = 150f
        val start = info.viewportStartOffset.toFloat()
        val end = info.viewportEndOffset.toFloat()
        val scroll = when {
            top < start + edge && dy < 0 -> dy
            top + cur.size > end - edge && dy > 0 -> dy
            else -> 0f
        }
        if (scroll != 0f) list.dispatchRawDelta(scroll)
    }

    internal fun end() {
        val key = dragged ?: return
        dragged = null
        swappedIn = null
        onDrop(key)
    }
}

/**
 * A [ReorderState] for [list]; [onSwap] and [onDrop] as described there
 * (the latest lambdas are used, so they may capture changing state).
 * Items need stable keys, the same ones passed to [reorderableItem].
 */
@Composable
fun rememberReorderState(list: LazyListState, onSwap: (Any, Any) -> Unit, onDrop: (Any) -> Unit): ReorderState {
    val state = remember(list) { ReorderState(list) }
    val swap by rememberUpdatedState(onSwap)
    val drop by rememberUpdatedState(onDrop)
    state.onSwap = { a, b -> swap(a, b) }
    state.onDrop = { drop(it) }
    return state
}

/**
 * [reorderable] plus the list's item animation, which the dragged item
 * leaves out (it follows the finger, not the animation). With fewer
 * animations (Settings → Appearance) entries jump into place; with none
 * they do not fade either.
 */
@Composable
fun LazyItemScope.reorderableItem(state: ReorderState, key: Any, longPress: Boolean = true): Modifier {
    val animations = LocalAnimations.current
    val fade = if (animations == Animations.OFF) null else spring<Float>(stiffness = Spring.StiffnessMediumLow)
    return Modifier.reorderable(state, key, longPress).animateItem(
        fadeInSpec = fade,
        placementSpec = if (state.dragged == key || animations != Animations.NORMAL) null else spring(
            stiffness = Spring.StiffnessMediumLow,
            visibilityThreshold = IntOffset.VisibilityThreshold,
        ),
        fadeOutSpec = fade,
    )
}

/**
 * Draws the item with [key] while it is dragged, and with [longPress] makes
 * the whole item draggable after a long press. Otherwise put [dragHandle]
 * on a handle inside the item.
 */
@Composable
fun Modifier.reorderable(state: ReorderState, key: Any, longPress: Boolean = true): Modifier {
    val haptics = LocalHapticFeedback.current
    val dragging = state.dragged == key
    val drawn = this
        .zIndex(if (dragging) 1f else 0f)
        .graphicsLayer { translationY = state.offsetOf(key) }
        .then(if (dragging) Modifier.shadow(8.dp) else Modifier)
    if (!longPress) return drawn
    return drawn.pointerInput(state, key) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            val pressed = awaitLongPressOrCancellation(down.id) ?: return@awaitEachGesture
            haptics.performHapticFeedback(HapticFeedbackType.LongPress)
            follow(state, key, pressed.id, 0f)
        }
    }
}

/** A drag handle: dragging it moves the item with [key] at once. */
@Composable
fun Modifier.dragHandle(state: ReorderState, key: Any): Modifier {
    val haptics = LocalHapticFeedback.current
    return pointerInput(state, key) {
        awaitEachGesture {
            val down = awaitFirstDown(requireUnconsumed = false)
            var over = Offset.Zero
            val moved = awaitTouchSlopOrCancellation(down.id) { change, slop ->
                change.consume()
                over = slop
            } ?: return@awaitEachGesture
            haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
            follow(state, key, moved.id, over.y)
        }
    }
}

/**
 * Drags the item with [key] with pointer [id] (moved by [first] so far)
 * until the finger is lifted.
 *
 * Every change is taken in the [PointerEventPass.Initial] pass, before the
 * item's own gestures and the list see it: a swipe on the row (SwipeRow)
 * or the list's scrolling can then neither take the drag over nor end it
 * while the finger is still down. When that finger is lifted and another
 * one is down, that one carries on.
 */
private suspend fun AwaitPointerEventScope.follow(state: ReorderState, key: Any, id: PointerId, first: Float) {
    state.start(key)
    if (state.dragged != key) return
    try {
        if (first != 0f) state.drag(first)
        var pointer = id
        while (true) {
            val event = awaitPointerEvent(PointerEventPass.Initial)
            val change = event.changes.firstOrNull { it.id == pointer } ?: break
            val dy = change.positionChangeIgnoreConsumed().y
            event.changes.forEach { it.consume() }
            if (!change.pressed) {
                pointer = event.changes.firstOrNull { it.pressed }?.id ?: break
                continue
            }
            if (dy != 0f) state.drag(dy)
        }
    } finally {
        state.end()
    }
}
