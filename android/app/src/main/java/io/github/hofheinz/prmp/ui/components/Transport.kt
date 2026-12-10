package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R

/**
 * Button sizes on the "Now playing" screens: play/pause largest, stop close
 * to it, previous/next and the 10 s skips next, the rest (shuffle, repeat,
 * favourite, volume, ...) a little larger than plain icon buttons. Every
 * button is at least 48 dp, the touch target size. All of it grows with the
 * interface size (tablets, the setting), as everything does.
 */
@Immutable
data class TransportSizes(
    val play: Dp,
    val playIcon: Dp,
    val stop: Dp,
    val stopIcon: Dp,
    val skip: Dp,
    val skipIcon: Dp,
    val other: Dp,
    val otherIcon: Dp,
    /** Between the buttons in a row. */
    val gap: Dp,
) {
    /** The main row at its widest: four skip buttons around play/pause. */
    val row: Dp get() = skip * 4 + play + gap * 4

    companion object {
        val Roomy = TransportSizes(72.dp, 40.dp, 64.dp, 36.dp, 56.dp, 40.dp, 52.dp, 30.dp, 2.dp)

        /** Small phones (320 dp) and large interface sizes: the main row still fits in one line. */
        val Compact = TransportSizes(72.dp, 40.dp, 56.dp, 32.dp, 48.dp, 36.dp, 48.dp, 26.dp, 0.dp)

        /** The sizes for a screen whose controls are [width] wide. */
        fun forWidth(width: Dp): TransportSizes = if (width >= Roomy.row) Roomy else Compact
    }
}

/** A secondary transport button (previous/next, skips, shuffle, volume, ...). */
@Composable
fun TransportButton(
    icon: ImageVector,
    description: String,
    size: Dp,
    iconSize: Dp,
    onClick: () -> Unit,
    enabled: Boolean = true,
    tint: Color = Color.Unspecified,
) {
    IconButton(onClick = onClick, enabled = enabled, modifier = Modifier.size(size)) {
        Icon(icon, description, Modifier.size(iconSize), tint = if (tint == Color.Unspecified) LocalContentColor.current else tint)
    }
}

/** Stop: nearly as large as play/pause, on a tonal background, so it is easy to find and hit. */
@Composable
fun StopButton(sizes: TransportSizes, onClick: () -> Unit, enabled: Boolean = true) {
    FilledTonalIconButton(onClick = onClick, enabled = enabled, modifier = Modifier.size(sizes.stop)) {
        Icon(Icons.Filled.Stop, stringResource(R.string.action_stop), Modifier.size(sizes.stopIcon))
    }
}
