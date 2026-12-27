package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Text
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/**
 * An item held at the edge of a long list makes the list scroll (0.8.54):
 * from one end to the other in one go, with the finger staying where it is.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w411dp-h800dp")
class ReorderScrollTest {
    @get:Rule
    val rule = createComposeRule()

    private var entries by mutableStateOf((0 until COUNT).toList())
    private val dropped = mutableListOf<Any>()
    private val list = LazyListState()

    private fun px(dp: Float) = with(rule.density) { dp.dp.toPx() }
    private fun touch(move: androidx.compose.ui.test.TouchInjectionScope.() -> Unit) =
        rule.onNodeWithTag("list").performTouchInput(move)

    /** Where a row is, in dp from the top of the list. */
    private fun topOf(n: Int) = rule.onNodeWithText("Row $n").getBoundsInRoot().top.value

    @Before
    fun show() {
        rule.setContent {
            val reorder = rememberReorderState(
                list,
                onSwap = { a, b ->
                    val (from, to) = entries.indexOf(a) to entries.indexOf(b)
                    entries = entries.toMutableList().apply { add(to, removeAt(from)) }
                },
                onDrop = { dropped += it },
            )
            LazyColumn(Modifier.height(HEIGHT.dp).testTag("list"), state = list, contentPadding = PaddingValues(16.dp)) {
                items(3) { Text("Something else $it", Modifier.height(100.dp)) }
                items(entries, key = { it }, contentType = { "row" }) { n ->
                    Box(reorderableItem(reorder, n, longPress = false).height(ROW.dp).fillMaxWidth()) {
                        Text("Row $n", Modifier.dragHandle(reorder, n).fillMaxWidth().height(ROW.dp))
                    }
                }
            }
        }
        rule.waitForIdle()
    }

    @Test
    fun fromOneEndToTheOtherAndBack() {
        // Row 1, below the other content.
        val from = topOf(1) + ROW / 2
        touch { down(Offset(px(100f), px(from))) }
        for (i in 1..20) touch { moveTo(Offset(px(100f), px(from + (HEIGHT - 5 - from) * i / 20))) }
        // Now the finger stays; the list goes on by itself.
        rule.waitForIdle()
        assertEquals((0 until COUNT).toList() - 1 + 1, entries)
        // At the end of the list, and on the screen.
        assertEquals(HEIGHT - 16 - ROW, topOf(1), 1f)

        // Up to the top: before the first row, not among the other content.
        for (i in 1..20) touch { moveTo(Offset(px(100f), px((HEIGHT - 5f) * (20 - i) / 20 + 5))) }
        rule.waitForIdle()
        assertEquals(listOf(1, 0) + (2 until COUNT), entries)
        assertTrue(dropped.isEmpty())
        touch { up() }
        rule.waitForIdle()
        assertEquals(listOf<Any>(1), dropped)
        assertTrue("row 1 is on the screen", topOf(1) in 0f..HEIGHT - ROW)
    }

    @Test
    fun fasterFurtherOut() {
        // How many rows the item passes in a second, held at y.
        fun distance(y: Float): Int {
            val from = topOf(0) + ROW / 2
            rule.mainClock.autoAdvance = false
            touch { down(Offset(px(100f), px(from))) }
            for (i in 1..10) {
                touch { moveTo(Offset(px(100f), px(from + (y - from) * i / 10))) }
                rule.mainClock.advanceTimeByFrame()
            }
            rule.mainClock.advanceTimeBy(100)
            val before = entries.indexOf(0)
            rule.mainClock.advanceTimeBy(1000)
            val way = entries.indexOf(0) - before
            touch { cancel() }
            rule.mainClock.autoAdvance = true
            rule.runOnIdle {
                entries = (0 until COUNT).toList()
                list.requestScrollToItem(0)
            }
            rule.waitForIdle()
            return way
        }
        val (middle, near, far) = listOf(HEIGHT / 2, HEIGHT - 70, HEIGHT + 20).map(::distance)
        assertEquals(0, middle)
        assertTrue("$near, $far", near in 1..5 && far in 15..25)
    }

    /** An item taken at the edge can be moved away from it in peace. */
    @Test
    fun takenAtTheEdge() {
        val last = list.layoutInfo.visibleItemsInfo.last { it.offset + it.size <= px(HEIGHT - 16) }.key as Int
        val from = topOf(last) + ROW / 2
        touch { down(Offset(px(100f), px(from))) }
        for (i in 1..15) touch { moveBy(Offset(0f, -px(4f))) }
        rule.waitForIdle()
        assertEquals(0, list.firstVisibleItemIndex)
        assertEquals(0, list.firstVisibleItemScrollOffset)
        assertEquals(last - 1, entries.indexOf(last))
        // On towards the edge it scrolls.
        for (i in 1..20) touch { moveBy(Offset(0f, px(4f))) }
        rule.waitForIdle()
        assertEquals(last, entries.last())
        touch { up() }
    }

    private companion object {
        const val COUNT = 100
        const val ROW = 64f
        const val HEIGHT = 600f
    }
}
