package io.github.hofheinz.prmp.ui.settings

import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.LibraryLayout
import io.github.hofheinz.prmp.data.QueueLongPress
import io.github.hofheinz.prmp.data.SwipeAction
import io.github.hofheinz.prmp.data.TapAction
import io.github.hofheinz.prmp.data.VolumeKeys
import io.github.hofheinz.prmp.ui.components.ChoiceSetting
import io.github.hofheinz.prmp.ui.components.SwitchSetting
import io.github.hofheinz.prmp.ui.components.label

fun TapAction.label(): Int = when (this) {
    TapAction.PLAY_FROM_HERE -> R.string.tap_play_from_here
    TapAction.PLAY_NOW -> R.string.tap_play_now
    TapAction.PLAY_NEXT -> R.string.action_play_next
    TapAction.ADD_TO_QUEUE -> R.string.action_add_to_queue
    TapAction.SHOW_MENU -> R.string.tap_menu
    TapAction.SHOW_INFO -> R.string.action_info
    TapAction.ADD_TO_PLAYLIST -> R.string.action_add_to_playlist
    TapAction.FAVORITE -> R.string.action_toggle_favorite
}

fun QueueLongPress.label(): Int = when (this) {
    QueueLongPress.REORDER -> R.string.long_press_reorder
    QueueLongPress.SHOW_MENU -> R.string.tap_menu
    QueueLongPress.PLAY_NOW -> R.string.action_play_this
    QueueLongPress.PLAY_NEXT -> R.string.action_play_next
    QueueLongPress.MOVE_TO_END -> R.string.action_move_to_end
    QueueLongPress.REMOVE -> R.string.action_remove
    QueueLongPress.FAVORITE -> R.string.action_toggle_favorite
    QueueLongPress.SHOW_INFO -> R.string.action_info
}

fun VolumeKeys.label(): Int = when (this) {
    VolumeKeys.OUTPUT -> R.string.volume_keys_output
    VolumeKeys.PLAYER -> R.string.volume_keys_player
    VolumeKeys.DEVICE -> R.string.volume_keys_device
}

fun LibraryLayout.label(): Int = when (this) {
    LibraryLayout.TILES -> R.string.layout_tiles
    LibraryLayout.LIST -> R.string.layout_list
}

/** "Behaviour" settings: what taps, long presses, swipes and the volume keys do on this device. */
@Composable
fun BehaviourSettings() {
    val settings = LocalContext.current.app.settings
    val p by settings.state.collectAsStateWithLifecycle()
    ChoiceSetting(R.string.settings_tap, TapAction.entries, p.tap, { it.label() }) { v -> settings.update { it.copy(tap = v) } }
    ChoiceSetting(R.string.settings_long_press, TapAction.entries, p.longPress, { it.label() }) { v -> settings.update { it.copy(longPress = v) } }
    ChoiceSetting(R.string.settings_queue_long_press, QueueLongPress.entries, p.queueLongPress, { it.label() }) { v ->
        settings.update { it.copy(queueLongPress = v) }
    }
    ChoiceSetting(R.string.settings_swipe_right, SwipeAction.entries, p.swipeStartToEnd, { it.label() }) { v ->
        settings.update { it.copy(swipeStartToEnd = v) }
    }
    ChoiceSetting(R.string.settings_swipe_left, SwipeAction.entries, p.swipeEndToStart, { it.label() }) { v ->
        settings.update { it.copy(swipeEndToStart = v) }
    }
    ChoiceSetting(R.string.settings_volume_keys, VolumeKeys.entries, p.volumeKeys, { it.label() }) { v -> settings.update { it.copy(volumeKeys = v) } }
    if (p.volumeKeys != VolumeKeys.DEVICE) {
        SwitchSetting(R.string.settings_volume_keys_outside, p.volumeKeysOutside, R.string.settings_volume_keys_outside_text) { v ->
            settings.update { it.copy(volumeKeysOutside = v) }
        }
    }
}
