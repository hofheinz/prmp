package io.github.hofheinz.prmp.ui.components

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.size
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeDown
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Favorite
import androidx.compose.material.icons.filled.FavoriteBorder
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.Stop
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.VolumeInfo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.NowButton
import kotlinx.coroutines.delay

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
    companion object {
        /** The sizes where there is room (the main row needs 304 dp): most phones in portrait. */
        val Roomy = TransportSizes(72.dp, 40.dp, 64.dp, 36.dp, 56.dp, 40.dp, 52.dp, 30.dp, 2.dp)

        /** Small phones (320 dp) and large interface sizes: the main row still fits in one line. */
        val Compact = TransportSizes(72.dp, 40.dp, 56.dp, 32.dp, 48.dp, 36.dp, 48.dp, 26.dp, 0.dp)

        /**
         * The largest sizes at which every one of [rows] fits into [width]
         * ("Now playing", rows as arranged in its settings): roomy, compact,
         * or compact made smaller, down to three quarters. A row that is
         * still too wide wraps.
         */
        fun forRows(width: Dp, rows: List<List<NowButton>>, volume: (TransportSizes) -> Dp): TransportSizes =
            forRows(width, rows) { z, b -> z.width(b, volume) }

        /** As above, with [widthOf] the width of a button at the sizes given. */
        fun forRows(width: Dp, rows: List<List<NowButton>>, widthOf: (TransportSizes, NowButton) -> Dp): TransportSizes {
            fun fits(z: TransportSizes) = rows.all { r ->
                r.isEmpty() || r.fold(0.dp) { w, b -> w + widthOf(z, b) } + z.gap * (r.size - 1) <= width
            }
            if (fits(Roomy)) return Roomy
            for (f in listOf(1f, 0.9f, 0.8f, 0.75f)) {
                val z = Compact.scaled(f)
                if (fits(z)) return z
            }
            return Compact.scaled(0.75f)
        }
    }

    /** These sizes times [f]. */
    fun scaled(f: Float): TransportSizes = if (f == 1f) this else TransportSizes(
        play * f, playIcon * f, stop * f, stopIcon * f, skip * f, skipIcon * f, other * f, otherIcon * f, gap * f,
    )

    /** How wide the button [b] is; [volume] gives the volume controls' width. */
    fun width(b: NowButton, volume: (TransportSizes) -> Dp): Dp = when (b) {
        NowButton.PLAY_PAUSE -> play
        NowButton.STOP -> stop
        NowButton.PREVIOUS, NowButton.NEXT -> skip
        NowButton.VOLUME -> volume(this)
        else -> other
    }
}

/**
 * A secondary transport button (previous/next, skips, shuffle, volume,
 * ...): [size] the touch target, [iconSize] the icon; [tint] unspecified
 * uses the content colour.
 */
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

/** How long the player may take for play or pause before the button shows that it is waited for. */
private const val SLOW_MS = 400L

/**
 * Play or pause, whatever plays; until the player has answered, another
 * press does nothing. A circle turns while what plays is [waiting] (for its
 * stream), or the player takes long. [filled] on "Now playing", plain in
 * bars.
 */
@Composable
fun PlayPauseButton(playing: Boolean, waiting: Boolean = false, enabled: Boolean = true, filled: Boolean = false, size: Dp = 48.dp, iconSize: Dp = 24.dp) {
    val repo = LocalContext.current.app.repository
    val busy by repo.playBusy.collectAsStateWithLifecycle()
    var slow by remember { mutableStateOf(false) }
    LaunchedEffect(busy) {
        slow = false
        if (busy) {
            delay(SLOW_MS)
            slow = true
        }
    }
    val icon = @Composable {
        when {
            waiting || slow -> CircularProgressIndicator(Modifier.size(iconSize * 0.8f), color = LocalContentColor.current, strokeWidth = 3.dp)
            playing -> Icon(Icons.Filled.Pause, stringResource(R.string.action_pause), Modifier.size(iconSize))
            else -> Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play), Modifier.size(iconSize))
        }
    }
    val press = { if (!busy) repo.togglePlay() }
    if (filled) FilledIconButton(press, Modifier.size(size), enabled, content = icon) else IconButton(press, Modifier.size(size), enabled, content = icon)
}

/** The favourite of a list's row: a filled heart while it is one ([on]). */
@Composable
fun HeartButton(on: Boolean, onClick: () -> Unit) {
    IconButton(onClick = onClick) {
        Icon(
            if (on) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
            stringResource(if (on) R.string.action_unfavorite else R.string.action_favorite),
            tint = if (on) MaterialTheme.colorScheme.primary else LocalContentColor.current,
        )
    }
}

/** The same among the buttons of "Now playing". */
@Composable
fun HeartTransport(on: Boolean, z: TransportSizes, onClick: () -> Unit) = TransportButton(
    if (on) Icons.Filled.Favorite else Icons.Filled.FavoriteBorder,
    stringResource(if (on) R.string.action_unfavorite else R.string.action_favorite),
    z.other,
    z.otherIcon,
    onClick,
    tint = if (on) MaterialTheme.colorScheme.primary else Color.Unspecified,
)

/** Stop: nearly as large as play/pause, on a tonal background, so it is easy to find and hit. */
@Composable
fun StopButton(sizes: TransportSizes, onClick: () -> Unit, enabled: Boolean = true) {
    FilledTonalIconButton(onClick = onClick, enabled = enabled, modifier = Modifier.size(sizes.stop)) {
        Icon(Icons.Filled.Stop, stringResource(R.string.action_stop), Modifier.size(sizes.stopIcon))
    }
}

/**
 * The buttons of a "Now playing" screen in the rows arranged in its
 * settings, the same for music, videos, live TV, radio and web pages. [widthOf] gives a
 * button's width at the sizes given, or null for one this screen does not
 * have (it is left out, an emptied row too); [button] draws one.
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
fun NowButtonRows(
    rows: List<List<NowButton>>,
    widthOf: (NowButton, TransportSizes) -> Dp?,
    modifier: Modifier = Modifier,
    button: @Composable (NowButton, TransportSizes) -> Unit,
) {
    BoxWithConstraints(modifier.fillMaxWidth()) {
        val shown = rows.map { r -> r.filter { widthOf(it, TransportSizes.Roomy) != null } }.filter { it.isNotEmpty() }
        val z = TransportSizes.forRows(maxWidth, shown) { zz, b -> widthOf(b, zz) ?: 0.dp }
        Column(verticalArrangement = Arrangement.spacedBy(8.dp), modifier = Modifier.fillMaxWidth()) {
            for (row in shown) {
                FlowRow(
                    horizontalArrangement = Arrangement.spacedBy(z.gap, Alignment.CenterHorizontally),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                    itemVerticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    for (b in row) button(b, z)
                }
            }
        }
    }
}

/** How wide [TvPowerButton] is at sizes [z]; null if the player cannot switch the TV (no HDMI-CEC). */
fun tvPowerWidth(s: PlayerStatus, z: TransportSizes): Dp? =
    if (s.power.cec) z.other else null

/**
 * Switches the TV off, as its own remote does (what plays stops or pauses,
 * by the player's setting), and on again while it is off:
 * what the player is set to start then starts. See [PlayerStatus.tvPowerOn].
 */
@Composable
fun TvPowerButton(s: PlayerStatus, z: TransportSizes) {
    val repo = LocalContext.current.app.repository
    val on = s.tvPowerOn
    TransportButton(
        Icons.Filled.PowerSettingsNew,
        stringResource(if (on) R.string.action_tv_on else R.string.action_tv_off),
        z.other,
        z.otherIcon,
        { repo.command { tvPower(on) } },
    )
}

/** How wide [VolumeButtons] are at sizes [z]; null if the volume cannot be changed. */
fun volumeWidth(vol: VolumeInfo, z: TransportSizes): Dp? =
    if (!vol.adjustable) null else z.other * 3 + if (vol.software && vol.level != null) 40.dp else 0.dp

/**
 * The volume controls: down, mute, the level (software volume), up. They
 * send to the player's configured volume control (CEC or software); the
 * caller shows them only if [vol] is adjustable.
 */
@Composable
fun VolumeButtons(vol: VolumeInfo, z: TransportSizes) {
    val repo = LocalContext.current.app.repository
    Row(verticalAlignment = Alignment.CenterVertically) {
        TransportButton(Icons.AutoMirrored.Filled.VolumeDown, stringResource(R.string.action_volume_down), z.other, z.otherIcon, { repo.volume("down") })
        TransportButton(
            Icons.AutoMirrored.Filled.VolumeOff,
            stringResource(if (vol.silent) R.string.action_unmute else R.string.action_mute),
            z.other,
            z.otherIcon,
            { repo.volume("mute") },
            tint = if (vol.silent) MaterialTheme.colorScheme.primary else Color.Unspecified,
        )
        if (vol.software && vol.level != null) Text(stringResource(R.string.volume_level, vol.level), style = MaterialTheme.typography.labelMedium)
        TransportButton(Icons.AutoMirrored.Filled.VolumeUp, stringResource(R.string.action_volume_up), z.other, z.otherIcon, { repo.volume("up") })
    }
}
