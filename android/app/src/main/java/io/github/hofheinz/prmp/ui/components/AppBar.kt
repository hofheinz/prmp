package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.RowScope
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarColors
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.TopAppBarScrollBehavior
import androidx.compose.runtime.Composable
import androidx.compose.runtime.compositionLocalOf
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp

/**
 * What plays, for the top bar of the screens ([TopPlayer]); null where it is
 * shown elsewhere, or nothing plays.
 */
val LocalTopPlayer = compositionLocalOf<(@Composable () -> Unit)?> { null }

/** The width [TopPlayer] gets in a top bar: as much as there is, within these. */
val TOP_PLAYER_LEAST = 240.dp
val TOP_PLAYER_MOST = 420.dp

/** Room between a screen's title and [TopPlayer], and beside it. */
private val GAP = 12.dp

/** The top bar of a screen: in wide windows with what plays ([LocalTopPlayer]) between its title and its buttons. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun AppBar(
    title: @Composable () -> Unit,
    navigationIcon: @Composable () -> Unit = {},
    actions: @Composable RowScope.() -> Unit = {},
    scrollBehavior: TopAppBarScrollBehavior? = null,
    colors: TopAppBarColors = TopAppBarDefaults.topAppBarColors(),
) {
    val player = LocalTopPlayer.current
    TopAppBar(
        title = if (player == null) title else ({ TitleAndPlayer(title, player) }),
        navigationIcon = navigationIcon,
        actions = actions,
        scrollBehavior = scrollBehavior,
        colors = colors,
    )
}

/** [title] at the start, [player] at the end; a long title is cut short before the player gets too small. */
@Composable
private fun TitleAndPlayer(title: @Composable () -> Unit, player: @Composable () -> Unit) {
    Layout(content = {
        Box { title() }
        Box { player() }
    }) { (t, p), c ->
        val gap = GAP.roundToPx()
        val least = minOf(TOP_PLAYER_LEAST.roundToPx(), c.maxWidth / 2)
        val width = (c.maxWidth - t.maxIntrinsicWidth(c.maxHeight) - 2 * gap).coerceIn(least, maxOf(least, TOP_PLAYER_MOST.roundToPx()))
        val shown = p.measure(Constraints(minWidth = width, maxWidth = width, maxHeight = c.maxHeight))
        val name = t.measure(Constraints(maxWidth = (c.maxWidth - width - 2 * gap).coerceAtLeast(0), maxHeight = c.maxHeight))
        val height = maxOf(shown.height, name.height)
        layout(c.maxWidth, height) {
            name.placeRelative(0, (height - name.height) / 2)
            shown.placeRelative(c.maxWidth - width - gap, (height - shown.height) / 2)
        }
    }
}
