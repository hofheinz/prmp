package io.github.hofheinz.prmp.ui.radio

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.RadioNow
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.NowButton
import io.github.hofheinz.prmp.ui.components.HeartTransport
import io.github.hofheinz.prmp.ui.components.NowButtonRows
import io.github.hofheinz.prmp.ui.components.PlayPauseButton
import io.github.hofheinz.prmp.ui.components.PlayingHeader
import io.github.hofheinz.prmp.ui.components.StopButton
import io.github.hofheinz.prmp.ui.components.TransportButton
import io.github.hofheinz.prmp.ui.components.TvPowerButton
import io.github.hofheinz.prmp.ui.components.VolumeButtons
import io.github.hofheinz.prmp.ui.components.tvPowerWidth
import io.github.hofheinz.prmp.ui.components.volumeWidth
import io.github.hofheinz.prmp.ui.pages.InfoPageButton
import io.github.hofheinz.prmp.ui.pages.infoPageWidth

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
 * now), its heart, play/pause, the neighbouring favourites, stop
 * and the volume.
 */
@Composable
fun RadioNowPlaying(s: PlayerStatus, r: RadioNow, rows: List<List<NowButton>>) {
    val repo = LocalContext.current.app.repository
    // Favourites decide the heart and what next/previous do.
    val favorites by repo.radioFavorites.state.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { repo.radioFavorites.load() }
    val station = r.station
    val favorite = favorites.value?.firstOrNull(station::sameAs)
    val hasNeighbours = (favorites.value?.size ?: 0) > if (favorite != null) 1 else 0
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(start = 24.dp, end = 24.dp, bottom = 24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        PlayingHeader(
            favorite?.name ?: station.name,
            r.title,
            listOf(stringResource(R.string.radio_title), stationDetails(station, r.codec, r.bitrate)).filter { it.isNotEmpty() }.joinToString(" · "),
        ) { StationLogo(favorite ?: station, 160.dp) }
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
        // the radio has: the station's heart, the neighbouring
        // favourites, play/pause, stop, the volume.
        val vol = s.volume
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
                NowButton.FAVORITE -> HeartTransport(favorite != null, z) { repo.setFavorite(favorite ?: station, favorite == null) }
                NowButton.PREVIOUS -> TransportButton(
                    Icons.Filled.SkipPrevious,
                    stringResource(R.string.radio_previous),
                    z.skip,
                    z.skipIcon,
                    { repo.command { previous() } },
                    enabled = hasNeighbours,
                )
                NowButton.PLAY_PAUSE -> PlayPauseButton(
                    r.state == "playing", r.state in setOf("loading", "buffering", "reconnecting"), filled = true, size = z.play, iconSize = z.playIcon,
                )
                NowButton.NEXT -> TransportButton(
                    Icons.Filled.SkipNext,
                    stringResource(R.string.radio_next),
                    z.skip,
                    z.skipIcon,
                    { repo.command { next() } },
                    enabled = hasNeighbours,
                )
                NowButton.STOP -> StopButton(z, onClick = { repo.command { stop() } })
                NowButton.VOLUME -> VolumeButtons(vol, z)
                NowButton.TV_OFF -> TvPowerButton(s, z)
                NowButton.INFO_PAGE -> InfoPageButton(s, info, z)
                else -> {}
            }
        }
    }
}
