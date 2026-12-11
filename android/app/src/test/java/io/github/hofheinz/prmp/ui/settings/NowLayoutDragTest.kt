package io.github.hofheinz.prmp.ui.settings

import androidx.compose.material3.MaterialTheme
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.test.getBoundsInRoot
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onAllNodesWithContentDescription
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performTouchInput
import androidx.compose.ui.unit.dp
import androidx.test.core.app.ApplicationProvider
import io.github.hofheinz.prmp.PrmpApp
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.data.NowButton
import io.github.hofheinz.prmp.data.NowLayout
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import kotlin.math.abs

/**
 * Dragging a button of the "Now playing" layout by its handle, slowly, into
 * another row: it stays under the finger, and the rest of the list does not
 * jump (0.6.16: the list moved for a moment when a row emptied or filled).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w411dp-h2400dp")
class NowLayoutDragTest {
    @get:Rule
    val rule = createComposeRule()

    private val app get() = ApplicationProvider.getApplicationContext<PrmpApp>()

    @Test
    fun dragIntoAnotherRowWithoutJumps() {
        app.settings.update { it.copy(now = NowLayout.DEFAULT) }
        rule.setContent { MaterialTheme { NowLayoutScreen(onBack = {}) } }
        rule.waitForIdle()

        val volume = rule.onNodeWithText(app.getString(R.string.now_button_volume))
        val anchor = rule.onNodeWithText(app.getString(R.string.now_buttons_hidden))
        val handles = rule.onAllNodesWithContentDescription(app.getString(R.string.action_drag))
        val volumeY = volume.getBoundsInRoot().let { (it.top.value + it.bottom.value) / 2 }
        val handle: Int = handles.fetchSemanticsNodes().indices.minBy { i: Int ->
            abs(handles[i].getBoundsInRoot().let { (it.top.value + it.bottom.value) / 2 } - volumeY)
        }
        val step = with(rule.density) { 3.dp.toPx() }
        val rowHeight = with(rule.density) { 56.dp.toPx() }

        handles[handle].performTouchInput { down(center) }
        // Past the touch slop: the drag starts.
        handles[handle].performTouchInput { moveBy(Offset(0f, -step * 6)) }
        rule.waitForIdle()
        val anchorTop = anchor.getBoundsInRoot().top.value
        var last = volume.getBoundsInRoot().top.value
        val trace = StringBuilder()
        // Up past the break into row 2, slowly (row 3 becomes empty).
        val steps = (rowHeight * 2.2f / step).toInt()
        for (i in 1..steps) {
            handles[handle].performTouchInput { moveBy(Offset(0f, -step)) }
            rule.waitForIdle()
            val top = volume.getBoundsInRoot().top.value
            val a = anchor.getBoundsInRoot().top.value
            trace.append("$i: item ${"%.1f".format(top)} (moved ${"%.1f".format(last - top)}), anchor ${"%.1f".format(a)}\n")
            // The item follows the finger, step by step.
            val moved = with(rule.density) { (last - top).dp.toPx() }
            assertTrue("item jumped at step $i:\n$trace", abs(moved - step) < step * 0.75f)
            // The list below stays where it is.
            assertEquals("list moved at step $i:\n$trace", anchorTop, a, 0.5f)
            last = top
        }
        handles[handle].performTouchInput { up() }
        rule.waitForIdle()
        assertEquals(
            listOf(NowButton.FAVORITE, NowButton.STOP, NowButton.INFO, NowButton.LYRICS, NowButton.VOLUME),
            app.settings.state.value.now.rows[1],
        )
    }
}
