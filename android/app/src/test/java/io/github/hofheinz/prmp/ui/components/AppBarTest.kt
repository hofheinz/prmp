package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.test.getUnclippedBoundsInRoot
import androidx.compose.ui.test.junit4.v2.createComposeRule
import androidx.compose.ui.test.onNodeWithTag
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpRect
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.width
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** The top bar with what plays between its title and its buttons. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [35], qualifiers = "w1280dp-h800dp-mdpi")
class AppBarTest {
    @get:Rule val rule = createComposeRule()

    private fun bounds(tag: String): DpRect = rule.onNodeWithTag(tag, useUnmergedTree = true).getUnclippedBoundsInRoot()

    /** [title]: the width it would take. (Texts have no true width in these tests.) */
    private fun bar(width: Dp, title: Dp, buttons: Int, player: Boolean = true) = rule.setContent {
        CompositionLocalProvider(LocalTopPlayer provides if (player) ({ Box(Modifier.fillMaxWidth().height(52.dp).testTag("player")) }) else null) {
            Box(Modifier.width(width).testTag("bar")) {
                AppBar(
                    title = { Box(Modifier.width(title).height(28.dp).testTag("title")) },
                    actions = { repeat(buttons) { Box(Modifier.size(48.dp).testTag("button $it")) } },
                )
            }
        }
    }

    private fun assertBeside() {
        assertTrue(bounds("title").right <= bounds("player").left)
        assertTrue(bounds("player").right <= bounds("button 0").left)
        assertTrue(bounds("button 0").left - bounds("player").right <= 24.dp)
    }

    @Test
    fun wideBar() {
        bar(1190.dp, 90.dp, 6)
        assertEquals(TOP_PLAYER_MOST, bounds("player").width)
        assertBeside()
        // It takes no height.
        assertEquals(64.dp, bounds("bar").bottom)
    }

    @Test
    fun longTitle() {
        bar(600.dp, 500.dp, 4)
        // They share the room there is.
        assertTrue(bounds("player").width > 180.dp)
        assertTrue(bounds("title").width > 150.dp)
        assertBeside()
    }

    @Test
    fun without() {
        bar(600.dp, 90.dp, 4, player = false)
        rule.onNodeWithTag("player").assertDoesNotExist()
        assertTrue(bounds("title").right <= bounds("button 0").left)
    }
}
