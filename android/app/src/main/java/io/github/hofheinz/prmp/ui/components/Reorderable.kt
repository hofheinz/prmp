package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitLongPressOrCancellation
import androidx.compose.foundation.gestures.awaitTouchSlopOrCancellation
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.VisibilityThreshold
import androidx.compose.animation.core.spring
import androidx.compose.foundation.lazy.LazyItemScope
import androidx.compose.foundation.lazy.LazyListItemInfo
import androidx.compose.foundation.lazy.LazyListLayoutInfo
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import io.github.hofheinz.prmp.data.Animations
import io.github.hofheinz.prmp.ui.theme.LocalAnimations
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.runtime.withFrameNanos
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
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import kotlin.math.max
import kotlin.math.min
import kotlinx.coroutines.flow.collectLatest

/** The list scrolls while an item is held within this distance (dp) of its edge … */
private const val INSIDE = 64f

/** … fastest when it is held this far beyond it. */
private const val OUTSIDE = 48f

/** How fast, in dp a second (a row of a list is about 72 dp high). */
private const val SLOWEST = 60f
private const val FASTEST = 1400f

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
 * the list has laid it out, within the list. After a swap, nothing more is
 * swapped until the list has laid out the new order, so a quick drag neither
 * swaps back and forth nor skips items.
 *
 * Held at the top or bottom edge, or beyond it, the item makes the list
 * scroll by itself, frame by frame ([frame]) and without the finger moving,
 * so an item gets from one end of a long list to the other in one go.
 */
@Stable
class ReorderState internal constructor(val list: LazyListState) {
    /** The key of the item being dragged, null while none. */
    var dragged by mutableStateOf<Any?>(null)
        private set
    private var top by mutableFloatStateOf(0f)
    private var swappedIn: LazyListLayoutInfo? = null

    /** Whether the list is to scroll by itself: [frame] is due. */
    internal var scrolling by mutableStateOf(false)
        private set

    // An item taken close to an edge scrolls the list only once it is moved
    // on towards that edge: from here on.
    private var above = 0f
    private var below = 0f

    internal var density = 1f
    internal var onSwap: (Any, Any) -> Unit = { _, _ -> }
    internal var onDrop: (Any) -> Unit = {}

    /** How far the item with [key] is drawn from its place in the list. */
    fun offsetOf(key: Any): Float {
        if (dragged != key) return 0f
        val info = list.layoutInfo
        val cur = info.item(key) ?: return 0f
        return shownTop(info, cur) - cur.offset
    }

    internal fun start(key: Any) {
        val info = list.layoutInfo
        val cur = info.item(key) ?: return
        dragged = key
        top = cur.offset.toFloat()
        swappedIn = null
        val inside = info.inside()
        above = min(inside, top)
        below = max(info.end() - inside, top + cur.size)
    }

    internal fun drag(dy: Float) {
        val key = dragged ?: return
        top += dy
        val info = list.layoutInfo
        val cur = info.item(key) ?: return
        val inside = info.inside()
        if (top > inside) above = inside
        if (top + cur.size < info.end() - inside) below = info.end() - inside
        swap()
        scrolling = speed(info, cur) != 0f
    }

    /** The next step of scrolling, [seconds] after the one before. */
    internal fun frame(seconds: Float) {
        val info = list.layoutInfo
        val cur = dragged?.let { info.item(it) }
        if (cur == null) {
            scrolling = false
            return
        }
        // The new order is laid out in this frame; go on in the next.
        if (info === swappedIn) {
            swappedIn = null
            return
        }
        val speed = speed(info, cur)
        // Where there is nothing to swap with (before the first and after the
        // last item, among other content), its place must not leave the
        // screen: the drag would end.
        val behind = if (speed < 0) cur.offset - shownTop(info, cur) else shownTop(info, cur) - cur.offset
        val far = 1.5f * info.others(cur).maxOf { it.size }
        val moved = if (speed == 0f || behind > far) 0f else list.dispatchRawDelta(speed * seconds)
        if (!swap() && moved == 0f) scrolling = false
    }

    /** Move the dragged item to the place it is held over, if that is another one. */
    private fun swap(): Boolean {
        val key = dragged ?: return false
        val info = list.layoutInfo
        val cur = info.item(key) ?: return false
        if (info === swappedIn) return false
        val top = shownTop(info, cur)
        val mid = top + cur.size / 2f
        val places = info.others(cur)
        // Beyond them all: the first or the last one.
        val target = when {
            mid < places.first().offset -> places.first()
            mid >= places.last().let { it.offset + it.size } -> places.last()
            else -> places.firstOrNull { mid >= it.offset && mid < it.offset + it.size }
        }
        if (target == null || target.key == key) return false
        // Past the middle of the item in the way (not just its edge).
        val past = if (target.index > cur.index) {
            top + cur.size > target.offset + target.size / 2f
        } else {
            top < target.offset + target.size / 2f
        }
        if (!past) return false
        // The list keeps its first visible item in place: when that one
        // moves, hold the scroll position instead. Requested for the next
        // layout pass itself (not a frame later, which made the list jump
        // for a moment).
        val first = list.firstVisibleItemIndex
        val firstOffset = list.firstVisibleItemScrollOffset
        swappedIn = info
        onSwap(key, target.key)
        if (cur.index == first || target.index == first) {
            list.requestScrollToItem(first, firstOffset)
        }
        return true
    }

    /** Where the dragged item is drawn: under the finger, but on the list. */
    private fun shownTop(info: LazyListLayoutInfo, cur: LazyListItemInfo): Float =
        min(max(top, min(0f, above)), max(info.end(), below) - cur.size)

    /** How fast to scroll (pixels a second, negative: up), 0: not at all. */
    private fun speed(info: LazyListLayoutInfo, cur: LazyListItemInfo): Float {
        val outside = OUTSIDE * density
        fun of(way: Float, all: Float): Float {
            val f = min(way / max(all, outside / 2), 1f)
            return (SLOWEST + (FASTEST - SLOWEST) * f * f) * density
        }
        val up = above - top
        val down = top + cur.size - below
        return when {
            up > 0 -> -of(up, above + outside)
            down > 0 -> of(down, info.end() + outside - below)
            else -> 0f
        }
    }

    private fun LazyListLayoutInfo.item(key: Any) = visibleItemsInfo.firstOrNull { it.key == key }

    /** The visible items [cur] can take the place of, and itself. */
    private fun LazyListLayoutInfo.others(cur: LazyListItemInfo) =
        visibleItemsInfo.filter { it.contentType == cur.contentType }

    /** Where the list's content ends on the screen (it begins at 0). */
    private fun LazyListLayoutInfo.end(): Float = (viewportEndOffset - afterContentPadding).toFloat()

    private fun LazyListLayoutInfo.inside(): Float = min(INSIDE * density, end() / 5)

    internal fun end() {
        val key = dragged ?: return
        dragged = null
        swappedIn = null
        scrolling = false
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
    state.density = LocalDensity.current.density
    LaunchedEffect(state) {
        snapshotFlow { state.scrolling }.collectLatest { on ->
            if (!on) return@collectLatest
            var last = withFrameNanos { it }
            while (true) {
                withFrameNanos { now ->
                    // A late frame does not make a leap.
                    state.frame(min((now - last) / 1e9f, 1 / 30f))
                    last = now
                }
            }
        }
    }
    return state
}

/**
 * [reorderable] plus the list's item animation, which the dragged item
 * leaves out (it follows the finger, not the animation). With fewer
 * animations (Settings → App) entries jump into place; with none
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
