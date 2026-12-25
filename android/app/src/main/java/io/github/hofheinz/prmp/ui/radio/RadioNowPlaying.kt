package io.github.hofheinz.prmp.ui.radio

import androidx.compose.foundation.layout.Arrangement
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
import io.github.hofheinz.prmp.data.NowButton
import io.github.hofheinz.prmp.ui.components.NowButtonRows
import io.github.hofheinz.prmp.ui.components.StopButton
import io.github.hofheinz.prmp.ui.components.TransportButton
import io.github.hofheinz.prmp.ui.components.TvPowerButton
import io.github.hofheinz.prmp.ui.pages.InfoPageButton
import io.github.hofheinz.prmp.ui.pages.infoPageWidth
import io.github.hofheinz.prmp.ui.components.VolumeButtons
import io.github.hofheinz.prmp.ui.components.tvPowerWidth
import io.github.hofheinz.prmp.ui.components.volumeWidth
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.nowplaying.CustomizeButton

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
fun RadioNowPlaying(s: PlayerStatus, r: RadioNow, rows: List<List<NowButton>>, onCustomize: () -> Unit) {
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
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            CustomizeButton(onCustomize)
            HelpAction("radio")
        }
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
        // The buttons as arranged for "Now playing" (its settings), those
        // the radio has: the station's favourite star, the neighbouring
        // favourites, play/pause, stop, the volume.
        val vol = s.volumeControl
        val info by repo.info.collectAsStateWithLifecycle()
        NowButtonRows(
            rows,
            { b, z ->
                when (b) {
                    NowButton.FAVORITE -> z.other
                    NowButton.PREVIOUS, NowButton.NEXT -> z.skip
                    NowButton.PLAY_PAUSE -> z.play
                    NowButton.STOP -> z.stop
                    NowButton.VOLUME -> volumeWidth(vol, z)
                    NowButton.TV_OFF -> tvPowerWidth(s, z)
                    NowButton.INFO_PAGE -> infoPageWidth(info, z)
                    else -> null
                }
            },
            Modifier.widthIn(max = 640.dp),
        ) { b, z ->
            when (b) {
                NowButton.FAVORITE -> TransportButton(
                    if (favorite != null) Icons.Filled.Star else Icons.Filled.StarBorder,
                    stringResource(if (favorite != null) R.string.action_unfavorite else R.string.action_favorite),
                    z.other,
                    z.otherIcon,
                    { vm.setFavorite(favorite ?: station, favorite == null) },
                    tint = if (favorite != null) MaterialTheme.colorScheme.primary else Color.Unspecified,
                )
                NowButton.PREVIOUS -> TransportButton(
                    Icons.Filled.SkipPrevious,
                    stringResource(R.string.radio_previous),
                    z.skip,
                    z.skipIcon,
                    { repo.command { previous() } },
                    enabled = hasNeighbours,
                )
                NowButton.PLAY_PAUSE -> FilledIconButton(onClick = repo::togglePlay, modifier = Modifier.size(z.play)) {
                    when (r.state) {
                        "loading", "buffering", "reconnecting" ->
                            CircularProgressIndicator(Modifier.size(32.dp), color = LocalContentColor.current, strokeWidth = 3.dp)
                        "playing" -> Icon(Icons.Filled.Pause, stringResource(R.string.action_pause), Modifier.size(z.playIcon))
                        else -> Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play), Modifier.size(z.playIcon))
                    }
                }
                NowButton.NEXT -> TransportButton(
                    Icons.Filled.SkipNext,
                    stringResource(R.string.radio_next),
                    z.skip,
                    z.skipIcon,
                    { repo.command { next() } },
                    enabled = hasNeighbours,
                )
                NowButton.STOP -> StopButton(z, onClick = { repo.command { radioStop() } })
                NowButton.VOLUME -> VolumeButtons(vol, z)
                NowButton.TV_OFF -> TvPowerButton(s, z)
                NowButton.INFO_PAGE -> InfoPageButton(s, info, z)
                else -> {}
            }
        }
    }
}
