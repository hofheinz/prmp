package io.github.hofheinz.prmp.ui.components

import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.grid.LazyGridState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.ui.theme.motion
import kotlin.math.roundToInt
import kotlinx.coroutines.delay

/**
 * A list with a [FastScrollbar] over it. In a list with a drag handle at the
 * end of its rows ([handles]) the bar keeps clear of them. [totalItems] and
 * [label] as there.
 */
@Composable
fun ScrollList(
    state: LazyListState = rememberLazyListState(),
    modifier: Modifier = Modifier,
    contentPadding: PaddingValues = PaddingValues(),
    handles: Boolean = false,
    totalItems: Int? = null,
    label: ((Int) -> String?)? = null,
    content: LazyListScope.() -> Unit,
) {
    Box(modifier.fillMaxSize()) {
        LazyColumn(Modifier.fillMaxSize(), state = state, contentPadding = contentPadding, content = content)
        FastScrollbar(state, Modifier.align(Alignment.TopEnd).padding(end = if (handles) 48.dp else 0.dp), totalItems, label)
    }
}

/** Where a lazy list or grid is: positions in items (fractional), counts in items. */
private class ScrollPosition(val first: Float, val visible: Int, val loaded: Int)

/**
 * A fast-scroll bar for a [LazyColumn][androidx.compose.foundation.lazy.LazyColumn]:
 * place it in a Box over the list, e.g. `Modifier.align(Alignment.TopEnd)`.
 *
 * [totalItems] is the length of the whole list when only part of it is
 * loaded (paging); dragging past the loaded items scrolls to the end so
 * that more pages load, and follows them while the finger stays put.
 * [label] gives the text for the bubble shown while dragging (null: none).
 */
@Composable
fun FastScrollbar(
    state: LazyListState,
    modifier: Modifier = Modifier,
    totalItems: Int? = null,
    label: ((Int) -> String?)? = null,
) {
    FastScrollbar(
        scrolling = state.isScrollInProgress,
        position = {
            val info = state.layoutInfo
            val items = info.visibleItemsInfo
            val firstSize = items.firstOrNull()?.size ?: 0
            val within = if (firstSize > 0) state.firstVisibleItemScrollOffset.toFloat() / firstSize else 0f
            ScrollPosition(state.firstVisibleItemIndex + within.coerceIn(0f, 1f), items.size, info.totalItemsCount)
        },
        scrollTo = { state.scrollToItem(it) },
        modifier = modifier,
        totalItems = totalItems,
        label = label,
    )
}

/** A fast-scroll bar for a [LazyVerticalGrid][androidx.compose.foundation.lazy.grid.LazyVerticalGrid]; see the list version. */
@Composable
fun FastScrollbar(
    state: LazyGridState,
    modifier: Modifier = Modifier,
    totalItems: Int? = null,
    label: ((Int) -> String?)? = null,
) {
    FastScrollbar(
        scrolling = state.isScrollInProgress,
        position = {
            val info = state.layoutInfo
            val items = info.visibleItemsInfo
            val first = items.firstOrNull()
            // Items per row: those on the first visible row.
            val perRow = if (first == null) 1 else items.count { it.row == first.row }.coerceAtLeast(1)
            val rowHeight = first?.size?.height ?: 0
            val within = if (rowHeight > 0) state.firstVisibleItemScrollOffset.toFloat() / rowHeight else 0f
            ScrollPosition(state.firstVisibleItemIndex + within.coerceIn(0f, 1f) * perRow, items.size, info.totalItemsCount)
        },
        scrollTo = { state.scrollToItem(it) },
        modifier = modifier,
        totalItems = totalItems,
        label = label,
    )
}

// Wide enough to hit: a visible 8 dp handle (12 dp while
// dragged) in a 48 dp touch target, at least 56 dp tall.
private val TouchWidth = 48.dp
private val ThumbWidth = 8.dp
private val ThumbWidthDragged = 12.dp
private val MinThumbHeight = 56.dp
private const val HIDE_AFTER_MS = 1500L

@Composable
private fun FastScrollbar(
    scrolling: Boolean,
    position: () -> ScrollPosition,
    scrollTo: suspend (Int) -> Unit,
    modifier: Modifier,
    totalItems: Int?,
    label: ((Int) -> String?)?,
) {
    var dragging by remember { mutableStateOf(false) }
    // While dragging: the thumb's top as a fraction of its travel, and the item wanted.
    var dragFraction by remember { mutableFloatStateOf(0f) }
    var target by remember { mutableIntStateOf(-1) }
    var shown by remember { mutableStateOf(false) }

    val p = position()
    val total = maxOf(p.loaded, totalItems ?: 0)
    val scrollable = total > 0 && p.visible in 1 until total

    LaunchedEffect(scrolling, dragging) {
        if (scrolling || dragging) {
            shown = true
        } else {
            delay(HIDE_AFTER_MS)
            shown = false
        }
    }
    val alpha by animateFloatAsState(if (shown && scrollable) 1f else 0f, motion(tween(if (shown) 150 else 400)), label = "scrollbar")

    // Scroll to the wanted item; past the loaded ones, to the last loaded one
    // (which loads more) and again whenever more arrive while still dragging.
    LaunchedEffect(target, p.loaded, dragging) {
        if (!dragging || target < 0 || p.loaded == 0) return@LaunchedEffect
        scrollTo(target.coerceAtMost(p.loaded - 1))
    }

    if (!scrollable && !dragging) return
    val span = (total - p.visible).coerceAtLeast(1)
    val fraction = if (dragging) dragFraction else (p.first / span).coerceIn(0f, 1f)

    // As wide as the touch target (wider only while the bubble shows); place it
    // at the list's right edge with Modifier.align(Alignment.TopEnd).
    BoxWithConstraints(modifier.fillMaxHeight()) {
        val density = LocalDensity.current
        val trackPx = constraints.maxHeight.toFloat()
        val thumbPx = with(density) {
            (trackPx * p.visible / total).coerceAtLeast(MinThumbHeight.toPx()).coerceAtMost(trackPx)
        }
        val travel = (trackPx - thumbPx).coerceAtLeast(1f)
        val currentSpan by rememberUpdatedState(span)
        val currentTotal by rememberUpdatedState(total)
        val currentTravel by rememberUpdatedState(travel)
        val currentFraction by rememberUpdatedState(fraction)

        fun aim(f: Float) {
            dragFraction = f.coerceIn(0f, 1f)
            // At the very end, the last item (lists stop with it at the bottom).
            target = if (dragFraction >= 0.999f) currentTotal - 1 else (dragFraction * currentSpan).roundToInt()
        }

        val thumbTop = (fraction * travel).roundToInt()
        // The touch target follows the thumb, and is there only while the bar
        // is shown, so taps on the list's right edge are not swallowed.
        Box(
            Modifier
                .align(Alignment.TopEnd)
                .offset { IntOffset(0, thumbTop) }
                .size(TouchWidth, with(density) { thumbPx.toDp() })
                .alpha(alpha)
                .then(
                    if (shown || dragging) Modifier.pointerInput(Unit) {
                        detectVerticalDragGestures(
                            onDragStart = {
                                aim(currentFraction)
                                dragging = true
                            },
                            onDragEnd = { dragging = false; target = -1 },
                            onDragCancel = { dragging = false; target = -1 },
                        ) { change, dy ->
                            change.consume()
                            aim(dragFraction + dy / currentTravel)
                        }
                    } else Modifier,
                ),
            contentAlignment = Alignment.CenterEnd,
        ) {
            Box(
                Modifier
                    .padding(end = 3.dp)
                    .width(if (dragging) ThumbWidthDragged else ThumbWidth)
                    .fillMaxHeight()
                    .background(
                        if (dragging) MaterialTheme.colorScheme.primary else MaterialTheme.colorScheme.onSurfaceVariant.copy(alpha = 0.6f),
                        CircleShape,
                    ),
            )
        }
        val text = if (dragging && label != null && p.loaded > 0 && target >= 0) label(target.coerceAtMost(p.loaded - 1)) else null
        if (text != null) {
            // The bubble sits left of the bar, level with the thumb; it takes no touches.
            val bubble = 56.dp
            Box(
                Modifier
                    .align(Alignment.TopEnd)
                    .offset {
                        val y = thumbTop + thumbPx / 2 - bubble.toPx() / 2
                        IntOffset(0, y.coerceIn(0f, (trackPx - bubble.toPx()).coerceAtLeast(0f)).roundToInt())
                    }
                    .padding(end = TouchWidth + 8.dp)
                    .widthIn(min = bubble)
                    .height(bubble)
                    .background(MaterialTheme.colorScheme.primaryContainer, RoundedCornerShape(bubble / 2))
                    .padding(horizontal = 12.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text,
                    style = MaterialTheme.typography.headlineSmall,
                    color = MaterialTheme.colorScheme.onPrimaryContainer,
                    textAlign = TextAlign.Center,
                    maxLines = 1,
                )
            }
        }
    }
}

/** The letter a sort key files under: its first letter, or # for digits and signs. */
fun indexLetter(s: String?): String? {
    val c = s?.trimStart()?.firstOrNull() ?: return null
    return if (c.isLetter()) c.uppercase() else "#"
}
