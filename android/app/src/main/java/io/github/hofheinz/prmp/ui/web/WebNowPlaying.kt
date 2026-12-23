package io.github.hofheinz.prmp.ui.web

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Fullscreen
import androidx.compose.material.icons.filled.FullscreenExit
import androidx.compose.material.icons.filled.Language
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Mouse
import androidx.compose.material.icons.filled.Tv
import androidx.compose.material3.Button
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.WebNow
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.NowButton
import io.github.hofheinz.prmp.ui.components.NowButtonRows
import io.github.hofheinz.prmp.ui.components.StopButton
import io.github.hofheinz.prmp.ui.components.TvPowerButton
import io.github.hofheinz.prmp.ui.components.VolumeButtons
import io.github.hofheinz.prmp.ui.components.tvPowerWidth
import io.github.hofheinz.prmp.ui.components.volumeWidth
import io.github.hofheinz.prmp.ui.help.HelpAction
import io.github.hofheinz.prmp.ui.nowplaying.CustomizeButton

/** What the page does, for the status line. */
@Composable
fun webStateText(w: WebNow): String = stringResource(
    when {
        !w.watching -> R.string.web_state_choosing
        !w.media -> R.string.web_state_page
        w.playing -> R.string.web_state_playing
        w.paused -> R.string.web_state_paused
        else -> R.string.web_state_loading
    },
)

/**
 * Now playing while a web page is open on the TV: its name and title, the
 * touchpad (to sign in, choose a match …), "Watch on the TV"
 * until the player has taken the page over, then full screen; play/pause
 * of its video, stop and the volume.
 */
@Composable
fun WebNowPlaying(s: PlayerStatus, w: WebNow, rows: List<List<NowButton>>, onCustomize: () -> Unit) {
    val repo = LocalContext.current.app.repository
    var remote by rememberSaveable { mutableStateOf(false) }
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.End) {
            CustomizeButton(onCustomize)
            HelpAction("web")
        }
        Icon(Icons.Filled.Language, null, Modifier.size(120.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
        Spacer(Modifier.height(16.dp))
        Text(
            w.name.ifBlank { w.url },
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        w.title.takeIf { it.isNotBlank() && it != w.name }?.let {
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
        Text(
            listOf(webStateText(w), w.page.ifBlank { w.url }).joinToString(" · "),
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            textAlign = TextAlign.Center,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
        Spacer(Modifier.height(16.dp))
        if (!w.watching) {
            // First choose (sign in, pick the match) on this device, then
            // hand the chosen video to the TV.
            Text(
                stringResource(if (w.handoff) R.string.web_choose_hint_mpv else R.string.web_choose_hint),
                style = MaterialTheme.typography.bodyMedium,
                textAlign = TextAlign.Center,
                modifier = Modifier.widthIn(max = 480.dp),
            )
            Spacer(Modifier.height(12.dp))
            // One above the other, full width: long labels stay readable
            // on a narrow phone.
            Column(Modifier.widthIn(max = 400.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Button(onClick = { repo.command { webWatch() } }, Modifier.fillMaxWidth()) {
                    Icon(Icons.Filled.Tv, null)
                    Text(stringResource(R.string.web_watch), Modifier.padding(start = 8.dp))
                }
                FilledTonalButton(onClick = { remote = true }, Modifier.fillMaxWidth()) {
                    Icon(Icons.Filled.Mouse, null)
                    Text(stringResource(R.string.web_remote), Modifier.padding(start = 8.dp))
                }
            }
        } else {
            Column(Modifier.widthIn(max = 400.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                FilledTonalButton(onClick = { remote = true }, Modifier.fillMaxWidth()) {
                    Icon(Icons.Filled.Mouse, null)
                    Text(stringResource(R.string.web_remote), Modifier.padding(start = 8.dp))
                }
                OutlinedButton(onClick = { repo.command { webFullscreen(!w.fullscreen) } }, Modifier.fillMaxWidth()) {
                    Icon(if (w.fullscreen) Icons.Filled.FullscreenExit else Icons.Filled.Fullscreen, null)
                    Text(
                        stringResource(if (w.fullscreen) R.string.web_fullscreen_off else R.string.web_fullscreen_on),
                        Modifier.padding(start = 8.dp),
                    )
                }
            }
        }
        Spacer(Modifier.height(16.dp))
        // The buttons as arranged for "Now playing", those a page has:
        // play/pause (of its video), stop (closes the page), the volume.
        val vol = s.volumeControl
        NowButtonRows(
            rows,
            { b, z ->
                when (b) {
                    NowButton.PLAY_PAUSE -> z.play
                    NowButton.STOP -> z.stop
                    NowButton.VOLUME -> volumeWidth(vol, z)
                    NowButton.TV_OFF -> tvPowerWidth(s, z)
                    else -> null
                }
            },
            Modifier.widthIn(max = 640.dp),
        ) { b, z ->
            when (b) {
                NowButton.PLAY_PAUSE -> FilledIconButton(onClick = repo::togglePlay, enabled = w.media, modifier = Modifier.size(z.play)) {
                    if (w.playing) {
                        Icon(Icons.Filled.Pause, stringResource(R.string.action_pause), Modifier.size(z.playIcon))
                    } else {
                        Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play), Modifier.size(z.playIcon))
                    }
                }
                NowButton.STOP -> StopButton(z, onClick = { repo.command { stop() } })
                NowButton.VOLUME -> VolumeButtons(vol, z)
                NowButton.TV_OFF -> TvPowerButton(s, z)
                else -> {}
            }
        }
    }
    if (remote) WebRemote { remote = false }
}

/** The mini player's bar while a page is open. */
@Composable
fun WebBar(w: WebNow, onOpen: () -> Unit, onToggle: () -> Unit) {
    Surface(tonalElevation = 3.dp, modifier = Modifier.fillMaxWidth().clickable(onClick = onOpen)) {
        Row(
            Modifier.navigationBarsPadding().padding(horizontal = 12.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Icon(Icons.Filled.Language, null, Modifier.size(40.dp), tint = MaterialTheme.colorScheme.onSurfaceVariant)
            Column(Modifier.weight(1f).padding(horizontal = 12.dp)) {
                Text(w.name.ifBlank { w.url }, maxLines = 1, overflow = TextOverflow.Ellipsis, style = MaterialTheme.typography.bodyLarge)
                Text(
                    w.title.takeIf { it.isNotBlank() && it != w.name } ?: webStateText(w),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            if (w.media) {
                IconButton(onClick = onToggle) {
                    if (w.playing) {
                        Icon(Icons.Filled.Pause, stringResource(R.string.action_pause))
                    } else {
                        Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play))
                    }
                }
            }
        }
    }
}
