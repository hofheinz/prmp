package io.github.hofheinz.prmp.ui.radio

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.VolumeDown
import androidx.compose.material.icons.automirrored.filled.VolumeOff
import androidx.compose.material.icons.automirrored.filled.VolumeUp
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Radio
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.filled.StarBorder
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.RadioNow
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.ui.components.StopButton
import io.github.hofheinz.prmp.ui.components.TransportButton
import io.github.hofheinz.prmp.ui.components.TransportSizes
import io.github.hofheinz.prmp.ui.help.HelpAction

/** What the station state means, for the status line. */
@Composable
fun radioStateText(r: RadioNow): String? = when (r.state) {
    "loading" -> stringResource(R.string.radio_state_loading)
    "buffering" -> stringResource(R.string.radio_state_buffering)
    "reconnecting" -> stringResource(R.string.radio_state_reconnecting)
    "paused" -> stringResource(R.string.radio_state_paused)
    "error" -> stringResource(R.string.radio_state_error)
    else -> null
}

/**
 * Now playing while the radio plays: the station (logo, name, what it plays
 * now), its favourite star, play/pause, the neighbouring favourites, stop
 * and the volume.
 */
@Composable
fun RadioNowPlaying(s: PlayerStatus, r: RadioNow) {
    val repo = LocalContext.current.app.repository
    // Favourites decide the star and what next/previous do.
    val vm: RadioViewModel = androidx.lifecycle.viewmodel.compose.viewModel()
    val state by vm.state.collectAsStateWithLifecycle()
    val station = r.station
    val favorite = state.favorites?.firstOrNull { it.url == station.url || (station.uuid != null && it.uuid == station.uuid) }
    val hasNeighbours = (state.favorites?.size ?: 0) > if (favorite != null) 1 else 0
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) { HelpAction("radio") }
        StationLogo(favorite ?: station, 160.dp)
        Spacer(Modifier.height(16.dp))
        Text(
            favorite?.name ?: station.name,
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        r.title?.takeIf { it.isNotBlank() }?.let {
            Spacer(Modifier.height(4.dp))
            Text(
                it,
                style = MaterialTheme.typography.titleMedium,
                color = MaterialTheme.colorScheme.primary,
                textAlign = TextAlign.Center,
                maxLines = 3,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.height(4.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Filled.Radio, null, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            Text(
                " " + listOfNotNull(
                    stringResource(R.string.radio_live),
                    stationDetails(station, r.codec, r.bitrate).takeIf { it.isNotEmpty() },
                ).joinToString(" · "),
                style = MaterialTheme.typography.bodyMedium,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
        radioStateText(r)?.let {
            Text(
                it,
                style = MaterialTheme.typography.labelLarge,
                color = if (r.state == "error") MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurfaceVariant,
                textAlign = TextAlign.Center,
            )
        }
        r.error?.takeIf { r.state == "error" || r.state == "reconnecting" }?.let {
            Text(it, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant, textAlign = TextAlign.Center)
        }
        Spacer(Modifier.height(16.dp))
        BoxWithConstraints(Modifier.widthIn(max = 640.dp).fillMaxWidth()) {
            val z = TransportSizes.forWidth(maxWidth)
            Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally) {
                Row(
                    horizontalArrangement = Arrangement.spacedBy(z.gap, Alignment.CenterHorizontally),
                    verticalAlignment = Alignment.CenterVertically,
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    TransportButton(
                        if (favorite != null) Icons.Filled.Star else Icons.Filled.StarBorder,
                        stringResource(if (favorite != null) R.string.action_unfavorite else R.string.action_favorite),
                        z.skip,
                        z.skipIcon,
                        { vm.setFavorite(favorite ?: station, favorite == null) },
                        tint = if (favorite != null) MaterialTheme.colorScheme.primary else Color.Unspecified,
                    )
                    TransportButton(
                        Icons.Filled.SkipPrevious,
                        stringResource(R.string.radio_previous),
                        z.skip,
                        z.skipIcon,
                        { repo.command { previous() } },
                        enabled = hasNeighbours,
                    )
                    FilledIconButton(onClick = repo::togglePlay, modifier = Modifier.size(z.play)) {
                        when (r.state) {
                            "loading", "buffering", "reconnecting" ->
                                CircularProgressIndicator(Modifier.size(32.dp), color = LocalContentColor.current, strokeWidth = 3.dp)
                            "playing" -> Icon(Icons.Filled.Pause, stringResource(R.string.action_pause), Modifier.size(z.playIcon))
                            else -> Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play), Modifier.size(z.playIcon))
                        }
                    }
                    TransportButton(
                        Icons.Filled.SkipNext,
                        stringResource(R.string.radio_next),
                        z.skip,
                        z.skipIcon,
                        { repo.command { next() } },
                        enabled = hasNeighbours,
                    )
                    // Balances the star, so play/pause stays in the middle.
                    Spacer(Modifier.size(z.skip))
                }
                Spacer(Modifier.height(8.dp))
                StopButton(z, onClick = { repo.command { radioStop() } })
            }
        }
        val vol = s.volumeControl
        if (vol.adjustable) {
            val z = TransportSizes.Roomy
            Spacer(Modifier.height(8.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                TransportButton(Icons.AutoMirrored.Filled.VolumeDown, stringResource(R.string.action_volume_down), z.other, z.otherIcon, { repo.volume("down") })
                TransportButton(
                    Icons.AutoMirrored.Filled.VolumeOff,
                    stringResource(if (vol.muted) R.string.action_unmute else R.string.action_mute),
                    z.other,
                    z.otherIcon,
                    { repo.volume("mute") },
                    tint = if (vol.muted) MaterialTheme.colorScheme.primary else Color.Unspecified,
                )
                if (vol.software && vol.level != null) Text(stringResource(R.string.volume_level, vol.level), style = MaterialTheme.typography.labelMedium)
                TransportButton(Icons.AutoMirrored.Filled.VolumeUp, stringResource(R.string.action_volume_up), z.other, z.otherIcon, { repo.volume("up") })
            }
        }
    }
}
