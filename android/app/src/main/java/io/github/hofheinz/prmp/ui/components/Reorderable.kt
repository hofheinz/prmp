package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.runtime.Composable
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
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex

/**
 * Drag-to-reorder for a LazyColumn: long-press an item, then drag it.
 *
 * The caller keeps a local copy of the list; [onSwap] moves an item in that
 * copy while dragging (keys of the dragged item and the one it passes), and
 * [onDrop] is called once at the end with the dragged key, so the change can
 * be sent to the player in one request.
 */
@Stable
class ReorderState internal constructor(val list: LazyListState) {
    var dragged by mutableStateOf<Any?>(null)
        private set
    var offset by mutableFloatStateOf(0f)
        private set

    internal var onSwap: (Any, Any) -> Unit = { _, _ -> }
    internal var onDrop: (Any) -> Unit = {}

    internal fun start(key: Any) {
        dragged = key
        offset = 0f
    }

    internal fun drag(dy: Float) {
        val key = dragged ?: return
        offset += dy
        val info = list.layoutInfo
        val cur = info.visibleItemsInfo.firstOrNull { it.key == key } ?: return
        val top = cur.offset + offset
        val mid = top + cur.size / 2f
        val target = info.visibleItemsInfo.firstOrNull { it.key != key && mid > it.offset && mid < it.offset + it.size }
        // Only swap with neighbours that belong to the reorderable items.
        if (target != null && target.contentType == cur.contentType && kotlin.math.abs(target.index - cur.index) == 1) {
            onSwap(key, target.key)
            offset -= if (target.index > cur.index) target.size else -target.size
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
        if (scroll != 0f) offset += list.dispatchRawDelta(scroll)
    }

    internal fun end() {
        val key = dragged ?: return
        dragged = null
        offset = 0f
        onDrop(key)
    }
}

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
        .graphicsLayer { translationY = if (dragging) state.offset else 0f }
        .then(if (dragging) Modifier.shadow(8.dp) else Modifier)
    if (!longPress) return drawn
    return drawn
        .pointerInput(state, key) {
            detectDragGesturesAfterLongPress(
                onDragStart = {
                    haptics.performHapticFeedback(HapticFeedbackType.LongPress)
                    state.start(key)
                },
                onDrag = { change, amount ->
                    change.consume()
                    state.drag(amount.y)
                },
                onDragEnd = state::end,
                onDragCancel = state::end,
            )
        }
}

/** A drag handle: dragging it moves the item with [key] at once. */
@Composable
fun Modifier.dragHandle(state: ReorderState, key: Any): Modifier {
    val haptics = LocalHapticFeedback.current
    return pointerInput(state, key) {
        detectDragGestures(
            onDragStart = {
                haptics.performHapticFeedback(HapticFeedbackType.GestureThresholdActivate)
                state.start(key)
            },
            onDrag = { change, amount ->
                change.consume()
                state.drag(amount.y)
            },
            onDragEnd = state::end,
            onDragCancel = state::end,
        )
    }
}
