package io.github.hofheinz.prmp.ui.videos

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.sizeIn
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.Article
import androidx.compose.material.icons.automirrored.filled.PlaylistPlay
import androidx.compose.material.icons.filled.Analytics
import androidx.compose.material.icons.filled.AspectRatio
import androidx.compose.material.icons.filled.Audiotrack
import androidx.compose.material.icons.filled.AvTimer
import androidx.compose.material.icons.filled.Crop
import androidx.compose.material.icons.filled.HighQuality
import androidx.compose.material.icons.filled.Reorder
import androidx.compose.material.icons.filled.Bookmarks
import androidx.compose.material.icons.filled.Forward10
import androidx.compose.material.icons.filled.Movie
import androidx.compose.material.icons.filled.Pause
import androidx.compose.material.icons.filled.PlayArrow
import androidx.compose.material.icons.filled.Replay10
import androidx.compose.material.icons.filled.SkipNext
import androidx.compose.material.icons.filled.SkipPrevious
import androidx.compose.material.icons.filled.Subtitles
import androidx.compose.material.icons.filled.SwapHoriz
import androidx.compose.material.icons.filled.TvOff
import androidx.compose.material3.AssistChip
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.Icon
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.VideoDecoder
import io.github.hofheinz.prmp.api.VideoNow
import io.github.hofheinz.prmp.api.VideoTrack
import io.github.hofheinz.prmp.api.VideoView
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.NowButton
import io.github.hofheinz.prmp.ui.components.NowButtonRows
import io.github.hofheinz.prmp.ui.components.Poster
import io.github.hofheinz.prmp.ui.components.StopButton
import io.github.hofheinz.prmp.ui.components.TransportButton
import io.github.hofheinz.prmp.ui.components.TransportSizes
import io.github.hofheinz.prmp.ui.components.TvPowerButton
import io.github.hofheinz.prmp.ui.pages.InfoPageButton
import io.github.hofheinz.prmp.ui.pages.infoPageWidth
import io.github.hofheinz.prmp.ui.components.VolumeButtons
import io.github.hofheinz.prmp.ui.components.tvPowerWidth
import io.github.hofheinz.prmp.ui.components.volumeWidth
import io.github.hofheinz.prmp.ui.formatDuration
import java.util.Locale
import io.github.hofheinz.prmp.ui.plural

/** Now playing while mpv shows a video on the TV: transport, tracks, chapters, titles. */
@Composable
fun VideoNowPlaying(s: PlayerStatus, v: VideoNow, position: Long, rows: List<List<NowButton>>) {
    val repo = LocalContext.current.app.repository
    val playBusy by repo.playBusy.collectAsStateWithLifecycle()
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        val channel = v.channel
        val online = v.online
        // In a list of online videos, next/previous change the video.
        val inList = online != null && online.count > 1
        if (channel != null) {
            io.github.hofheinz.prmp.ui.tv.ChannelLogo(channel, 128)
        } else if (online != null) {
            io.github.hofheinz.prmp.ui.online.Thumbnail(online.thumbnail, 320)
        } else {
            Poster(v.id, v.hasPoster, 512, Modifier.sizeIn(maxWidth = 220.dp, maxHeight = 330.dp), corner = 10.dp)
        }
        Spacer(Modifier.height(16.dp))
        Text(
            if (channel != null && channel.number > 0) "${channel.number} · ${channel.name}" else v.title,
            style = MaterialTheme.typography.headlineSmall,
            textAlign = TextAlign.Center,
        )
        if (online != null) {
            val line = listOfNotNull(
                online.channel,
                if (inList) stringResource(R.string.online_n_of_m, online.index + 1, online.count) else null,
                online.list,
            ).joinToString(" · ")
            if (line.isNotEmpty()) Text(line, style = MaterialTheme.typography.titleMedium, textAlign = TextAlign.Center)
            // A playlist goes on by itself unless autoplay is off (0.8.18).
            val autoplay = s.onlineAutoplay
            if (online.isPlaylist && inList && autoplay != null) {
                FilterChip(
                    selected = autoplay,
                    onClick = { repo.command { setOptions(onlineAutoplay = !autoplay) } },
                    label = { Text(stringResource(R.string.online_autoplay)) },
                    leadingIcon = { Icon(Icons.AutoMirrored.Filled.PlaylistPlay, null, Modifier.size(18.dp)) },
                )
            }
        }
        if (v.episode != null) {
            Text(
                listOfNotNull(
                    (v.episodeSeason ?: v.season)?.let { stringResource(R.string.video_season_episode, it, v.episode) } ?: stringResource(R.string.video_episode_n, v.episode),
                    if (v.episodesLeft > 0) plural(R.plurals.video_next_episodes, v.episodesLeft) else null,
                ).joinToString(" · "),
                style = MaterialTheme.typography.titleMedium,
                textAlign = TextAlign.Center,
            )
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(Icons.Filled.Movie, null, Modifier.size(16.dp), tint = MaterialTheme.colorScheme.primary)
            Text(
                " " + if (channel != null) {
                    stringResource(if (v.state == "loading") R.string.tv_tuning else R.string.tv_live)
                } else if (online != null) {
                    stringResource(if (v.state == "loading") R.string.starting_opening else if (online.live) R.string.online_live_on_tv else R.string.online_on_tv)
                } else if (v.state == "loading") {
                    stringResource(R.string.starting_opening)
                } else {
                    listOfNotNull(stringResource(R.string.video_on_tv), v.year?.toString()).joinToString(" · ")
                },
                style = MaterialTheme.typography.titleSmall,
                color = MaterialTheme.colorScheme.primary,
            )
        }
        if (!v.picture) {
            Text(
                stringResource(R.string.video_picture_off_note),
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
        }
        v.decoder?.let { DecoderLine(it, v.output) }
        if (channel != null) io.github.hofheinz.prmp.ui.tv.OnAir(channel)
        if (channel != null && s.server?.capabilities?.contains("teletext") == true) {
            val nav = io.github.hofheinz.prmp.ui.LocalNavigator.current
            androidx.compose.material3.TextButton(onClick = { nav.teletext(channel.id) }) {
                Icon(Icons.AutoMirrored.Filled.Article, null, Modifier.padding(end = 8.dp))
                Text(stringResource(R.string.ttx_title))
            }
        }
        Spacer(Modifier.height(16.dp))
        // Live (a channel, a live stream): no position to show or set.
        if (channel == null && online?.live != true) Column(Modifier.widthIn(max = 640.dp)) {
            val duration = v.durationMs ?: 0L
            var dragging by remember { mutableStateOf<Float?>(null) }
            val shown = dragging?.let { (it * duration).toLong() } ?: position
            Slider(
                value = if (duration > 0) (shown.toFloat() / duration).coerceIn(0f, 1f) else 0f,
                onValueChange = { dragging = it },
                onValueChangeFinished = {
                    dragging?.let { f -> repo.command { seek((f * duration).toLong()) } }
                    dragging = null
                },
                enabled = duration > 0,
                modifier = Modifier.fillMaxWidth(),
            )
            Row(Modifier.fillMaxWidth()) {
                Text(formatDuration(shown), style = MaterialTheme.typography.labelMedium)
                Spacer(Modifier.weight(1f))
                Text(formatDuration(duration.takeIf { it > 0 }), style = MaterialTheme.typography.labelMedium)
            }
        }
        Spacer(Modifier.height(8.dp))
        // The buttons as arranged for "Now playing" (its settings), those a
        // video has: previous/next (chapter, channel, video in a list),
        // play/pause with the 10 s skips around it (not live TV), stop, back
        // to the last channel (live TV only), TV off, the volume with the
        // picture switch. Without the volume, the switch
        // gets a row of its own.
        val vol = s.volumeControl
        // Picture off, sound on (capability video_picture): next to mute, highlighted while off.
        val pictureSwitch = "video_picture" in s.server?.capabilities.orEmpty()
        val pictureButton: @Composable (TransportSizes) -> Unit = { z ->
            TransportButton(
                Icons.Filled.TvOff,
                stringResource(if (v.picture) R.string.video_picture_off else R.string.video_picture_on),
                z.other,
                z.otherIcon,
                { repo.command { videoSelect(picture = !v.picture) } },
                tint = if (!v.picture) MaterialTheme.colorScheme.primary else Color.Unspecified,
            )
        }
        val volumeShown = vol.adjustable && rows.any { NowButton.VOLUME in it }
        val info by repo.info.collectAsStateWithLifecycle()
        NowButtonRows(
            rows,
            { b, z ->
                when (b) {
                    NowButton.PREVIOUS, NowButton.NEXT -> z.skip
                    NowButton.PLAY_PAUSE -> if (channel == null) z.play + (z.skip + z.gap) * 2 else z.play
                    NowButton.STOP -> z.stop
                    NowButton.LAST_CHANNEL -> z.other.takeIf { channel != null && "tv_previous" in s.server?.capabilities.orEmpty() }
                    NowButton.TV_OFF -> tvPowerWidth(s, z)
                    NowButton.INFO_PAGE -> infoPageWidth(info, z)
                    NowButton.VOLUME -> volumeWidth(vol, z)?.let { w -> if (pictureSwitch) w + 16.dp + z.other else w }
                    else -> null
                }
            },
            Modifier.widthIn(max = 640.dp),
        ) { b, z ->
            when (b) {
                NowButton.PREVIOUS -> TransportButton(
                    Icons.Filled.SkipPrevious,
                    stringResource(if (channel != null) R.string.tv_channel_down else if (inList) R.string.online_previous else R.string.video_previous_chapter),
                    z.skip,
                    z.skipIcon,
                    { repo.command { previous() } },
                )
                NowButton.PLAY_PAUSE -> Row(horizontalArrangement = Arrangement.spacedBy(z.gap), verticalAlignment = Alignment.CenterVertically) {
                    if (channel == null) {
                        TransportButton(
                            Icons.Filled.Replay10, stringResource(R.string.video_back_10), z.skip, z.skipIcon,
                            { repo.command { seek((position - 10_000).coerceAtLeast(0)) } },
                        )
                    }
                    // Until the player has answered, a second press waits (it
                    // would only repeat the first, the button not yet changed).
                    FilledIconButton(onClick = repo::togglePlay, enabled = !playBusy, modifier = Modifier.size(z.play)) {
                        when (v.state) {
                            "loading", "buffering" -> CircularProgressIndicator(Modifier.size(32.dp), color = LocalContentColor.current, strokeWidth = 3.dp)
                            "playing" -> Icon(Icons.Filled.Pause, stringResource(R.string.action_pause), Modifier.size(z.playIcon))
                            else -> Icon(Icons.Filled.PlayArrow, stringResource(R.string.action_play), Modifier.size(z.playIcon))
                        }
                    }
                    if (channel == null) {
                        TransportButton(
                            Icons.Filled.Forward10, stringResource(R.string.video_forward_10), z.skip, z.skipIcon,
                            { repo.command { seek(position + 10_000) } },
                        )
                    }
                }
                NowButton.NEXT -> TransportButton(
                    Icons.Filled.SkipNext,
                    stringResource(if (channel != null) R.string.tv_channel_up else if (inList) R.string.online_next else R.string.video_next_chapter),
                    z.skip,
                    z.skipIcon,
                    { repo.command { next() } },
                )
                NowButton.STOP -> StopButton(z, onClick = { repo.command { stop() } })
                NowButton.LAST_CHANNEL -> TransportButton(
                    Icons.Filled.SwapHoriz,
                    v.previousChannel?.let { stringResource(R.string.tv_back_to, it.name) } ?: stringResource(R.string.tv_last_channel),
                    z.other,
                    z.otherIcon,
                    { repo.startCommand { force -> tvPlay(previous = true, force = force) } },
                    enabled = v.previousChannel != null,
                )
                NowButton.TV_OFF -> TvPowerButton(s, z)
                NowButton.INFO_PAGE -> InfoPageButton(s, info, z)
                NowButton.VOLUME -> Row(verticalAlignment = Alignment.CenterVertically) {
                    VolumeButtons(vol, z)
                    if (pictureSwitch) {
                        Spacer(Modifier.width(16.dp))
                        pictureButton(z)
                    }
                }
                else -> {}
            }
        }
        if (pictureSwitch && !volumeShown) pictureButton(TransportSizes.Roomy)
        Spacer(Modifier.height(8.dp))
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), modifier = Modifier.widthIn(max = 640.dp)) {
            val audio = v.tracks.filter { it.type == "audio" }
            val subs = v.tracks.filter { it.type == "sub" }
            val accessible = stringResource(R.string.video_audio_accessible)
            val label = { t: VideoTrack -> trackLabel(t, accessible) }
            if (audio.size > 1) {
                Picker(
                    Icons.Filled.Audiotrack,
                    audio.firstOrNull { it.selected }?.let { label(it) } ?: stringResource(R.string.video_audio),
                    audio.map { label(it) to it.selected },
                ) { i -> repo.command { videoSelect(audio = audio[i].id.toString()) } }
            }
            if (subs.isNotEmpty()) {
                val off = stringResource(R.string.video_subtitles_off)
                Picker(
                    Icons.Filled.Subtitles,
                    subs.firstOrNull { it.selected }?.let { label(it) } ?: off,
                    listOf(off to subs.none { it.selected }) + subs.map { label(it) to it.selected },
                ) { i -> repo.command { videoSelect(sub = if (i == 0) "no" else subs[i - 1].id.toString()) } }
            }
            if (v.chapters.size > 1) {
                val names = v.chapters.mapIndexed { i, c ->
                    (c.title ?: stringResource(R.string.video_chapter_n, i + 1)) + " · " + formatDuration(c.startMs)
                }
                Picker(
                    Icons.Filled.Bookmarks,
                    v.chapter?.let { c -> v.chapters.getOrNull(c)?.title ?: stringResource(R.string.video_chapter_n, c + 1) } ?: stringResource(R.string.video_chapters),
                    names.mapIndexed { i, n -> n to (i == v.chapter) },
                ) { i -> repo.command { videoSelect(chapter = i) } }
            }
            // Blu-ray/DVD titles: the main film is chosen; extras are other titles.
            // (A series disc: episodes are chosen on the disc's page.)
            val titles = v.discTitles.filter { (it.lengthMs ?: 0) >= 60_000 }
            if (titles.size > 1 && v.season == null) {
                Picker(
                    Icons.Filled.Movie,
                    titleLabel(v.playlists, v.discTitle ?: titles.first().id),
                    titles.map { titleLabel(v.playlists, it.id) + " · " + formatDuration(it.lengthMs) to (it.id == v.discTitle) },
                ) { i -> repo.command { videoSelect(title = titles[i].id) } }
            }
        }
        // How the picture is shown (capability video_view, 0.7.3).
        if ("video_view" in s.server?.capabilities.orEmpty() && v.picture) {
            v.view?.let { view -> PictureControls(view) { repo.command(it) } }
        }
    }
}

/**
 * "HEVC 3840×2160 10-bit · software decoding · 312 frames dropped", and
 * below "TV 3840×2160 · 23.98 Hz · profile hevc+hdr".
 */
@Composable
private fun DecoderLine(d: VideoDecoder, out: io.github.hofheinz.prmp.api.VideoOutput?) {
    val dropped = d.dropped + d.decoderDropped
    var line = listOfNotNull(
        d.picture.takeIf { it.isNotEmpty() },
        if (d.software) stringResource(R.string.video_decoding_software) else stringResource(R.string.video_decoding_hardware, d.hwdec),
        if (dropped > 0) pluralStringResource(R.plurals.video_frames_dropped, dropped.coerceAtMost(Int.MAX_VALUE.toLong()).toInt(), dropped) else null,
    ).joinToString(" · ")
    if (out != null) {
        val mode = out.mode?.let { stringResource(R.string.video_output_mode, io.github.hofheinz.prmp.api.displayModeLabel(it)) }
        val profiles = out.profiles.takeIf { it.isNotEmpty() }?.let { stringResource(R.string.video_output_profiles, it.joinToString("+")) }
        listOfNotNull(mode, profiles).takeIf { it.isNotEmpty() }?.let { line += "\n" + it.joinToString(" · ") }
    }
    Text(
        line,
        style = MaterialTheme.typography.labelMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
        textAlign = TextAlign.Center,
    )
}

/** "Deutsch · AC3 5.1 · Commentary"; [accessible] names an audio description. */
private fun trackLabel(t: VideoTrack, accessible: String): String {
    // The codes German broadcasters give their audio description and clear
    // speech are no languages: the label says what they are.
    val lang = t.lang?.takeUnless { t.accessible && it.lowercase() in setOf("qad", "qks", "mis") }?.let { code -> Locale.forLanguageTag(code).getDisplayLanguage(Locale.getDefault()).takeIf { it.isNotBlank() && it != code } ?: code }
    val channels = when (t.channels) {
        null -> null
        1 -> "mono"
        2 -> "2.0"
        6 -> "5.1"
        8 -> "7.1"
        else -> "${t.channels} ch"
    }
    val codec = t.codec?.uppercase()?.replace("TRUEHD", "TrueHD")
    // mpv names flagged tracks "visual impaired" itself: in the app's language instead.
    val title = t.title?.takeUnless { t.accessible && it.lowercase() in setOf("visual impaired", "hearing impaired") }
    val parts = listOfNotNull(
        lang,
        listOfNotNull(codec, channels).joinToString(" ").takeIf { it.isNotEmpty() },
        title,
        if (t.accessible && title == null) accessible else null,
        if (t.forced) "forced" else null,
    )
    return parts.joinToString(" · ").ifEmpty { "#${t.id}" }
}

/** Deinterlacing, aspect, zoom (black bars), quality, audio delay and mpv's statistics on the TV. */
@Composable
private fun PictureControls(view: VideoView, send: (suspend io.github.hofheinz.prmp.api.ApiClient.() -> Unit) -> Unit) {
    val deinterlace = mapOf(
        "no" to stringResource(R.string.video_deinterlace_no),
        "auto" to stringResource(R.string.video_deinterlace_auto),
        "yes" to stringResource(R.string.video_deinterlace_yes),
    )
    val zoom = mapOf(
        "normal" to stringResource(R.string.video_zoom_normal),
        "bars" to stringResource(R.string.video_zoom_bars),
        "fill" to stringResource(R.string.video_zoom_fill),
    )
    val quality = mapOf(
        "fast" to stringResource(R.string.video_quality_fast),
        "normal" to stringResource(R.string.video_quality_normal),
        "high" to stringResource(R.string.video_quality_high),
    )
    val original = stringResource(R.string.video_aspect_auto)
    val aspect = { a: String -> if (a == "auto") original else a }
    val delays = listOf(-300L, -200L, -100L, -50L, 0L, 50L, 100L, 200L, 300L)
    val delayLabel = @Composable { ms: Long -> stringResource(R.string.video_audio_delay, if (ms > 0) "+$ms" else ms.toString()) }
    val delayOptions = (delays + view.audioDelayMs).distinct().sorted()
    val delayLabels = delayOptions.map { delayLabel(it) }
    Spacer(Modifier.height(8.dp))
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.CenterHorizontally), modifier = Modifier.widthIn(max = 640.dp)) {
        Picker(Icons.Filled.Crop, zoom[view.zoom] ?: view.zoom, VideoView.ZOOMS.map { (zoom[it] ?: it) to (it == view.zoom) }) { i ->
            send { videoSelect(zoom = VideoView.ZOOMS[i]) }
        }
        Picker(
            Icons.Filled.AspectRatio,
            stringResource(R.string.video_aspect, aspect(view.aspect)),
            VideoView.ASPECTS.map { aspect(it) to (it == view.aspect) },
        ) { i -> send { videoSelect(aspect = VideoView.ASPECTS[i]) } }
        Picker(
            Icons.Filled.Reorder,
            stringResource(R.string.video_deinterlace, deinterlace[view.deinterlace] ?: view.deinterlace),
            VideoView.DEINTERLACE.map { (deinterlace[it] ?: it) to (it == view.deinterlace) },
        ) { i -> send { videoSelect(deinterlace = VideoView.DEINTERLACE[i]) } }
        Picker(
            Icons.Filled.HighQuality,
            stringResource(R.string.video_quality, quality[view.quality] ?: view.quality),
            VideoView.QUALITIES.map { (quality[it] ?: it) to (it == view.quality) },
        ) { i -> send { videoSelect(quality = VideoView.QUALITIES[i]) } }
        Picker(Icons.Filled.AvTimer, delayLabel(view.audioDelayMs), delayLabels.mapIndexed { i, l -> l to (delayOptions[i] == view.audioDelayMs) }) { i ->
            send { videoSelect(audioDelayMs = delayOptions[i]) }
        }
        FilterChip(
            selected = view.info,
            onClick = { send { videoSelect(info = !view.info) } },
            label = { Text(stringResource(R.string.video_info)) },
            leadingIcon = { Icon(Icons.Filled.Analytics, null, Modifier.size(18.dp)) },
        )
    }
}

@Composable
private fun Picker(icon: ImageVector, label: String, options: List<Pair<String, Boolean>>, onPick: (Int) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        AssistChip(onClick = { open = true }, label = { Text(label, maxLines = 1) }, leadingIcon = { Icon(icon, null, Modifier.size(18.dp)) })
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            options.forEachIndexed { i, (text, selected) ->
                DropdownMenuItem(
                    text = { Text(text, color = if (selected) MaterialTheme.colorScheme.primary else LocalContentColor.current) },
                    onClick = {
                        open = false
                        onPick(i)
                    },
                )
            }
        }
    }
}
