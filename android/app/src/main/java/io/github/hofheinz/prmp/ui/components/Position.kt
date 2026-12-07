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
    // While a video plays, its position (from mpv) counts.
    fun now(s: StatusSnapshot?) = if (s?.status?.video != null) s.videoPositionNow() else s?.positionNow() ?: 0L
    fun ticking(s: StatusSnapshot?) = s?.status?.let { st -> st.video?.let { it.state == "playing" } ?: (st.state == PlayState.PLAYING) } == true
    var pos by remember { mutableLongStateOf(now(snap)) }
    LaunchedEffect(snap) {
        pos = now(snap)
        while (ticking(snap)) {
            delay(250)
            pos = now(snap)
        }
    }
    return pos
}
