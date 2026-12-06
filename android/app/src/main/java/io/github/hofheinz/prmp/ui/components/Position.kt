package io.github.hofheinz.prmp.ui.components

import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.data.StatusSnapshot
import kotlinx.coroutines.delay

/** Current playback position, ticking while the player plays. */
@Composable
fun rememberPosition(snap: StatusSnapshot?): Long {
    var pos by remember { mutableLongStateOf(snap?.positionNow() ?: 0L) }
    LaunchedEffect(snap) {
        pos = snap?.positionNow() ?: 0L
        while (snap?.status?.state == PlayState.PLAYING) {
            delay(250)
            pos = snap.positionNow()
        }
    }
    return pos
}
