package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.PlaylistPlay
import androidx.compose.material.icons.filled.Delete
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.Info
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.VerticalAlignBottom
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.SwipeToDismissBox
import androidx.compose.material3.SwipeToDismissBoxValue
import androidx.compose.material3.Text
import androidx.compose.material3.rememberSwipeToDismissBoxState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.data.SwipeAction
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** The string resource naming this action (settings, the background shown while swiping). */
fun SwipeAction.label(): Int = when (this) {
    SwipeAction.NONE -> R.string.swipe_none
    SwipeAction.REMOVE -> R.string.action_remove
    SwipeAction.PLAY_NOW -> R.string.action_play_now
    SwipeAction.PLAY_NEXT -> R.string.action_play_next
    SwipeAction.MOVE_TO_END -> R.string.action_move_to_end
    SwipeAction.FAVORITE -> R.string.action_toggle_favorite
    SwipeAction.SHOW_INFO -> R.string.action_info
}

private fun SwipeAction.icon(): ImageVector? = when (this) {
    SwipeAction.NONE -> null
    SwipeAction.REMOVE -> Icons.Filled.Delete
    SwipeAction.PLAY_NOW -> Icons.Filled.PlayArrow
    SwipeAction.PLAY_NEXT -> Icons.AutoMirrored.Filled.PlaylistPlay
    SwipeAction.MOVE_TO_END -> Icons.Filled.VerticalAlignBottom
    SwipeAction.FAVORITE -> Icons.Filled.Favorite
    SwipeAction.SHOW_INFO -> Icons.Filled.Info
}

/** How long a row swiped away stays so while the player has not removed it. */
private const val REMOVED_MS = 3_000L

/**
 * A row that can be swiped to either side to trigger [startToEnd] or
 * [endToStart] (as configured; [SwipeAction.NONE] disables that side).
 * [onAction] performs the action; a removed row stays swiped away until the
 * list drops it, any other springs back. Start and end follow the layout
 * direction.
 */
@Composable
fun SwipeRow(
    startToEnd: SwipeAction,
    endToStart: SwipeAction,
    onAction: (SwipeAction) -> Unit,
    modifier: Modifier = Modifier,
    content: @Composable () -> Unit,
) {
    val state = rememberSwipeToDismissBoxState()
    val scope = rememberCoroutineScope()
    SwipeToDismissBox(
        state = state,
        modifier = modifier,
        enableDismissFromStartToEnd = startToEnd != SwipeAction.NONE,
        enableDismissFromEndToStart = endToStart != SwipeAction.NONE,
        onDismiss = { value ->
            val action = if (value == SwipeToDismissBoxValue.StartToEnd) startToEnd else endToStart
            onAction(action)
            scope.launch {
                // Still here after a while: the player did not remove it.
                if (action == SwipeAction.REMOVE) delay(REMOVED_MS)
                state.reset()
            }
        },
        backgroundContent = {
            val dir = state.dismissDirection
            val action = when (dir) {
                SwipeToDismissBoxValue.StartToEnd -> startToEnd
                SwipeToDismissBoxValue.EndToStart -> endToStart
                SwipeToDismissBoxValue.Settled -> SwipeAction.NONE
            }
            val color = if (action == SwipeAction.REMOVE) MaterialTheme.colorScheme.errorContainer else MaterialTheme.colorScheme.tertiaryContainer
            val onColor = if (action == SwipeAction.REMOVE) MaterialTheme.colorScheme.onErrorContainer else MaterialTheme.colorScheme.onTertiaryContainer
            Row(
                Modifier.fillMaxSize().background(if (action == SwipeAction.NONE) MaterialTheme.colorScheme.surface else color).padding(horizontal = 24.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = if (dir == SwipeToDismissBoxValue.EndToStart) Arrangement.End else Arrangement.Start,
            ) {
                action.icon()?.let { Icon(it, null, tint = onColor) }
                if (action != SwipeAction.NONE) {
                    Text(stringResource(action.label()), color = onColor, modifier = Modifier.padding(horizontal = 12.dp))
                }
            }
        },
    ) { content() }
}
