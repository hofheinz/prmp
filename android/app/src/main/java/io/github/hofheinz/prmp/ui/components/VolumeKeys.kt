package io.github.hofheinz.prmp.ui.components

import android.view.KeyEvent
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeDown
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.VolumeKeys
import kotlinx.coroutines.delay

/** The volume command for a key, or null for other keys. */
fun volumeCommand(keyCode: Int): String? = when (keyCode) {
    KeyEvent.KEYCODE_VOLUME_UP -> "up"
    KeyEvent.KEYCODE_VOLUME_DOWN -> "down"
    KeyEvent.KEYCODE_VOLUME_MUTE -> "mute"
    else -> null
}

/** A volume key press sent to the player, for [VolumeFlash]. */
data class VolumePress(val keys: VolumeKeys, val cmd: String, val serial: Long)

/**
 * Handle a volume key in the app: send it to the player as [keys] says
 * (held keys repeat; mute only once). Returns whether the key was taken.
 */
fun handleVolumeKey(event: KeyEvent, keys: VolumeKeys, repo: PlayerRepository, onPress: (VolumePress) -> Unit): Boolean {
    val cmd = volumeCommand(event.keyCode) ?: return false
    if (keys == VolumeKeys.DEVICE || repo.server.value == null) return false
    if (event.action == KeyEvent.ACTION_DOWN && (cmd != "mute" || event.repeatCount == 0)) {
        repo.volume(cmd, keys.target)
        onPress(VolumePress(keys, cmd, System.nanoTime()))
    }
    return true
}

/**
 * A short note at the top of the screen after a volume key: the player's
 * level, or for the TV (whose level is not known) the direction.
 */
@Composable
fun VolumeFlash(press: VolumePress?, repo: PlayerRepository) {
    var visible by remember { mutableStateOf(false) }
    LaunchedEffect(press) {
        if (press == null) return@LaunchedEffect
        visible = true
        delay(1500)
        visible = false
    }
    val status by repo.status.collectAsStateWithLifecycle()
    val player = status?.status?.volumeControl?.player
    Box(Modifier.fillMaxSize().safeDrawingPadding().padding(top = 8.dp), contentAlignment = Alignment.TopCenter) {
        AnimatedVisibility(visible && press != null, enter = fadeIn(), exit = fadeOut()) {
            val p = press ?: return@AnimatedVisibility
            Surface(
                shape = RoundedCornerShape(24.dp),
                color = MaterialTheme.colorScheme.inverseSurface,
                contentColor = MaterialTheme.colorScheme.inverseOnSurface,
                shadowElevation = 4.dp,
            ) {
                Row(
                    Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    val muted = p.keys == VolumeKeys.PLAYER && player?.muted == true
                    Icon(
                        when {
                            muted || (p.keys == VolumeKeys.TV && p.cmd == "mute") -> Icons.AutoMirrored.Filled.VolumeOff
                            p.cmd == "down" -> Icons.AutoMirrored.Filled.VolumeDown
                            else -> Icons.AutoMirrored.Filled.VolumeUp
                        },
                        null,
                        Modifier.size(24.dp),
                    )
                    if (p.keys == VolumeKeys.PLAYER && player != null) {
                        Text(stringResource(R.string.volume_keys_player_level, player.level))
                        LinearProgressIndicator(
                            progress = { if (player.muted) 0f else player.level / 100f },
                            modifier = Modifier.width(96.dp),
                            color = MaterialTheme.colorScheme.inversePrimary,
                        )
                    } else {
                        val tv = p.keys == VolumeKeys.TV
                        Text(
                            stringResource(
                                when (p.cmd) {
                                    "up" -> if (tv) R.string.volume_keys_tv_up else R.string.volume_keys_up
                                    "down" -> if (tv) R.string.volume_keys_tv_down else R.string.volume_keys_down
                                    else -> if (tv) R.string.volume_keys_tv_mute else R.string.volume_keys_mute
                                },
                            ),
                        )
                    }
                }
            }
        }
    }
}
