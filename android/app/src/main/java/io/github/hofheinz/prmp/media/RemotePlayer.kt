
package io.github.hofheinz.prmp.media

import android.os.Looper
import androidx.core.net.toUri
import androidx.media3.common.DeviceInfo
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.Player
import androidx.media3.common.SimpleBasePlayer
import androidx.media3.common.util.UnstableApi
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.QueueEntry
import io.github.hofheinz.prmp.api.RepeatMode
import io.github.hofheinz.prmp.api.Track
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.UiPrefs
import io.github.hofheinz.prmp.data.VolumeKeys
import io.github.hofheinz.prmp.ui.components.active
import io.github.hofheinz.prmp.ui.components.level
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.guava.future
import kotlinx.coroutines.launch

/**
 * A Media3 player that mirrors the remote player, so Android shows the
 * media notification and lock-screen controls and routes the hardware
 * volume keys to the player (remote playback) as Settings say: its own
 * volume (absolute) or the TV/soundbar's by CEC (relative); or leaves them
 * to this device.
 *
 * The playlist is a window of previous/current/next queue items: enough for
 * the system controls, and small however long the queue is.
 *
 * How the player's state maps to the session (rebuilt by [getState] on
 * every change of status, queue, connection or settings):
 * - a video, channel, recording or online video (`status.video`): one item
 *   with title, year and poster; position and duration from mpv;
 *   buffering while loading or waiting for data;
 * - the radio (`status.radio`): one live item (station, ICY title, logo);
 *   no seeking, shuffle or repeat; next and previous step through the
 *   favourites;
 * - a web page (`status.web`): one item named after the page; play/pause
 *   act on the page's video; next and previous are offered as for the
 *   radio and go to the player's `next`/`previous` as they are;
 * - music: the queue window, with shuffle and repeat;
 * - nothing (or not paired): idle, an empty playlist.
 *
 * There is no `COMMAND_STOP`: nothing in Android's controls is a stop
 * button, but Media3 sends a stop when the notification is swiped away, and
 * some headsets do when they are switched off. Meant for players that play
 * on this device, it would turn the TV black for everyone (0.8.48).
 *
 * Commands go to the player through [PlayerRepository.exec]; play may ask
 * to take the TV over ([PlayerRepository.execStart]). Seeking to another
 * item of the window plays that queue item. The state shown is always the
 * player's: a command changes it only when the player reports back.
 * Runs on the main looper, with [scope] (main thread) for commands.
 */
@androidx.annotation.OptIn(UnstableApi::class)
class RemotePlayer(
    private val repo: PlayerRepository,
    private val settings: StateFlow<UiPrefs>,
    private val scope: CoroutineScope,
) :
    SimpleBasePlayer(Looper.getMainLooper()) {

    /** Item IDs of the current window, matching the playlist indices. */
    private var windowIds: List<Long> = emptyList()

    /** The commands for music and videos, without the volume. */
    private val commands = Player.Commands.Builder().addAll(
        COMMAND_PLAY_PAUSE,
        COMMAND_GET_CURRENT_MEDIA_ITEM,
        COMMAND_GET_METADATA,
        COMMAND_GET_TIMELINE,
        COMMAND_SEEK_TO_NEXT,
        COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
        COMMAND_SEEK_TO_PREVIOUS,
        COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
        COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
        COMMAND_SEEK_TO_MEDIA_ITEM,
        COMMAND_SET_SHUFFLE_MODE,
        COMMAND_SET_REPEAT_MODE,
    ).build()

    /** With the volume keys going to the player: remote playback with its volume. */
    private val volumeCommands = commands.buildUpon().addAll(
        COMMAND_GET_DEVICE_VOLUME,
        COMMAND_ADJUST_DEVICE_VOLUME_WITH_FLAGS,
        COMMAND_SET_DEVICE_VOLUME_WITH_FLAGS,
    ).build()

    /** The radio: no seeking, shuffle or repeat; next and previous step through the favourites. */
    private val radioCommands = commands.buildUpon().removeAll(
        COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
        COMMAND_SEEK_TO_MEDIA_ITEM,
        COMMAND_SET_SHUFFLE_MODE,
        COMMAND_SET_REPEAT_MODE,
    ).build()
    private val radioVolumeCommands = volumeCommands.buildUpon().removeAll(
        COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM,
        COMMAND_SEEK_TO_MEDIA_ITEM,
        COMMAND_SET_SHUFFLE_MODE,
        COMMAND_SET_REPEAT_MODE,
    ).build()

    /** A web page: as the radio, without next and previous (nothing to step through). */
    private val webCommands = radioCommands.buildUpon().removeAll(
        COMMAND_SEEK_TO_NEXT,
        COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
        COMMAND_SEEK_TO_PREVIOUS,
        COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
    ).build()
    private val webVolumeCommands = radioVolumeCommands.buildUpon().removeAll(
        COMMAND_SEEK_TO_NEXT,
        COMMAND_SEEK_TO_NEXT_MEDIA_ITEM,
        COMMAND_SEEK_TO_PREVIOUS,
        COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM,
    ).build()

    /** Remote playback with a volume of 0…100: the system sends the volume keys here. */
    private val remoteInfo = DeviceInfo.Builder(DeviceInfo.PLAYBACK_TYPE_REMOTE).setMinVolume(0).setMaxVolume(100).build()
    /** Local playback: the volume keys stay with this device. */
    private val localInfo = DeviceInfo.Builder(DeviceInfo.PLAYBACK_TYPE_LOCAL).build()

    /** Where the volume keys go outside the app, or null: to this device. */
    private val keys: VolumeKeys?
        get() = settings.value.let { p ->
            p.volumeKeys.takeIf { p.volumeKeysOutside && it.active(repo.status.value?.status?.volumeControl) }
        }

    // After all properties: the first collection runs at once (Main.immediate)
    // and calls getState().
    init {
        scope.launch {
            combine(repo.status, repo.queue, repo.connection, settings) { _, _, _, _ -> }.collect { invalidateState() }
        }
    }

    /**
     * The session's view of the player now (see the class). Also records the
     * queue item ids of the window for [handleSeek].
     */
    override fun getState(): State {
        val snap = repo.status.value
        val api = repo.api
        val keys = keys
        val level = keys?.level(snap?.status?.volumeControl)
        val builder = State.Builder()
            .setAvailableCommands(if (keys != null) volumeCommands else commands)
            .setDeviceInfo(if (keys != null) remoteInfo else localInfo)
        when {
            // The level is known (software volume): the system slider shows it.
            level != null -> builder.setDeviceVolume(level.level).setIsDeviceMuted(level.muted)
            // With CEC the TV's volume is unknown (no reliable reading); keep
            // the slider in the middle so that both directions always work.
            keys != null -> builder.setDeviceVolume(50).setIsDeviceMuted(false)
        }
        val s = snap?.status
        val video = s?.video
        if (video != null && api != null) {
            // A video on the TV: one item, without the queue.
            windowIds = emptyList()
            val meta = MediaMetadata.Builder()
                .setTitle(video.title)
                .setReleaseYear(video.year)
                .apply { if (video.hasPoster) setArtworkUri(api.posterUrl(video.id, 512).toUri()) }
                .setIsPlayable(true)
                .setIsBrowsable(false)
                .build()
            val item = MediaItemData.Builder("video-${video.id}")
                .setMediaItem(MediaItem.Builder().setMediaId("video-${video.id}").setMediaMetadata(meta).build())
                .apply { video.durationMs?.let { setDurationUs(it * 1000) } }
                .build()
            val playing = video.state == "playing"
            return builder
                .setPlaylist(listOf(item))
                .setCurrentMediaItemIndex(0)
                .setContentPositionMs(PositionSupplier.getExtrapolating(snap.videoPositionNow(), if (playing) 1f else 0f))
                .setPlayWhenReady(video.running || video.state == "loading", PLAY_WHEN_READY_CHANGE_REASON_REMOTE)
                .setPlaybackState(if (video.state == "loading" || video.state == "buffering") STATE_BUFFERING else STATE_READY)
                .build()
        }
        val radio = s?.radio
        if (radio != null && api != null) {
            // The radio: one item, the station and what it plays now.
            windowIds = emptyList()
            val st = radio.station
            val title = radio.title?.takeIf { it.isNotBlank() }
            val meta = MediaMetadata.Builder()
                .setTitle(title ?: st.name)
                .setArtist(if (title != null) st.name else null)
                .setStation(st.name)
                .apply { st.favId?.takeIf { st.hasLogo }?.let { setArtworkUri(api.radioLogoUrl(it).toUri()) } }
                .setIsPlayable(true)
                .setIsBrowsable(false)
                .build()
            val item = MediaItemData.Builder("radio")
                .setMediaItem(MediaItem.Builder().setMediaId("radio").setMediaMetadata(meta).build())
                .setIsDynamic(true)
                .build()
            val waiting = radio.state == "loading" || radio.state == "buffering" || radio.state == "reconnecting"
            return builder
                .setAvailableCommands(if (keys != null) radioVolumeCommands else radioCommands)
                .setPlaylist(listOf(item))
                .setCurrentMediaItemIndex(0)
                .setContentPositionMs(0)
                .setPlayWhenReady(radio.running, PLAY_WHEN_READY_CHANGE_REASON_REMOTE)
                .setPlaybackState(if (waiting) STATE_BUFFERING else STATE_READY)
                .build()
        }
        val web = s?.web
        if (web != null && api != null) {
            // A web page: one item, its name and title.
            windowIds = emptyList()
            val meta = MediaMetadata.Builder()
                .setTitle(web.name.ifBlank { web.url })
                .setArtist(web.title.takeIf { it.isNotBlank() && it != web.name })
                .setIsPlayable(true)
                .setIsBrowsable(false)
                .build()
            val item = MediaItemData.Builder("web")
                .setMediaItem(MediaItem.Builder().setMediaId("web").setMediaMetadata(meta).build())
                .setIsDynamic(true)
                .build()
            return builder
                .setAvailableCommands(if (keys != null) webVolumeCommands else webCommands)
                .setPlaylist(listOf(item))
                .setCurrentMediaItemIndex(0)
                .setContentPositionMs(0)
                .setPlayWhenReady(web.playing, PLAY_WHEN_READY_CHANGE_REASON_REMOTE)
                .setPlaybackState(STATE_READY)
                .build()
        }
        val current = s?.current
        if (s == null || current == null || api == null) {
            windowIds = emptyList()
            return builder.setPlaybackState(STATE_IDLE).build()
        }
        val order = repo.queue.value?.inPlayOrder().orEmpty()
        val idx = order.indexOfFirst { it.id == current.itemId }
        val window = mutableListOf<QueueEntry>()
        var currentIndex = 0
        if (idx < 0) {
            window += QueueEntry(current.itemId, current.track)
        } else {
            val prev = order.getOrNull(idx - 1) ?: order.lastOrNull()?.takeIf { s.repeat == RepeatMode.ALL && order.size > 1 }
            val next = order.getOrNull(idx + 1) ?: order.firstOrNull()?.takeIf { s.repeat == RepeatMode.ALL && order.size > 1 }
            if (prev != null) {
                window += prev
                currentIndex = 1
            }
            window += order[idx].copy(track = order[idx].track ?: current.track)
            if (next != null) window += next
        }
        windowIds = window.map { it.id }
        val items = window.mapIndexed { i, e ->
            val dur = if (i == currentIndex) s.durationMs ?: e.track?.durationMs else e.track?.durationMs
            MediaItemData.Builder(e.id)
                .setMediaItem(mediaItem(e, api))
                .apply { if (dur != null) setDurationUs(dur * 1000) }
                .build()
        }
        return builder
            .setPlaylist(items)
            .setCurrentMediaItemIndex(currentIndex)
            .setContentPositionMs(PositionSupplier.getExtrapolating(snap.positionNow(), if (s.state == PlayState.PLAYING) 1f else 0f))
            .setPlayWhenReady(s.state == PlayState.PLAYING, PLAY_WHEN_READY_CHANGE_REASON_REMOTE)
            .setPlaybackState(STATE_READY)
            .setShuffleModeEnabled(s.shuffle)
            .setRepeatMode(
                when (s.repeat) {
                    RepeatMode.OFF -> REPEAT_MODE_OFF
                    RepeatMode.ALL -> REPEAT_MODE_ALL
                    RepeatMode.ONE -> REPEAT_MODE_ONE
                },
            )
            .build()
    }

    /** A queue entry as a media item, with its cover (512 px) as artwork. */
    private fun mediaItem(e: QueueEntry, api: ApiClient): MediaItem {
        val t: Track? = e.track
        val meta = MediaMetadata.Builder()
            .setTitle(t?.title)
            .setArtist(t?.artist)
            .setAlbumTitle(t?.album)
            .setAlbumArtist(t?.albumartist)
            .setTrackNumber(t?.trackNo)
            .setDiscNumber(t?.discNo)
            .apply { if (!t?.albumId.isNullOrEmpty()) setArtworkUri(api.coverUrl(t.albumId, 512).toUri()) }
            .setIsPlayable(true)
            .setIsBrowsable(false)
            .build()
        return MediaItem.Builder().setMediaId(e.id.toString()).setMediaMetadata(meta).build()
    }

    /** Runs a command on [scope]; Media3 waits for the future before it updates the state. */
    private fun run(block: suspend () -> Unit): ListenableFuture<*> = scope.future { block() }

    /** Commands are not passed on (see [unheard]). */
    private var deaf = false

    /**
     * Do [block] without passing on what it asks this player: when Android
     * winds the media session down it pauses its player first, but ours
     * plays elsewhere and goes on. Main thread.
     */
    fun unheard(block: () -> Unit) {
        deaf = true
        try {
            block()
        } finally {
            deaf = false
        }
    }

    override fun handleSetPlayWhenReady(playWhenReady: Boolean): ListenableFuture<*> =
        if (deaf) {
            Futures.immediateVoidFuture()
        } else {
            run { if (playWhenReady) repo.execStart { force -> play(force = force) } else repo.exec { pause() } }
        }

    override fun handleSeek(mediaItemIndex: Int, positionMs: Long, seekCommand: Int) = run {
        when (seekCommand) {
            COMMAND_SEEK_TO_NEXT, COMMAND_SEEK_TO_NEXT_MEDIA_ITEM -> repo.exec { next() }
            COMMAND_SEEK_TO_PREVIOUS, COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM -> repo.exec { previous() }
            else -> {
                val cur = repo.status.value?.status?.current?.itemId
                val target = windowIds.getOrNull(mediaItemIndex)
                if (target == null || target == cur) {
                    repo.exec { seek(positionMs.coerceAtLeast(0)) }
                } else {
                    repo.execStart { force -> play(itemId = target, force = force) }
                }
            }
        }
    }

    override fun handleSetShuffleModeEnabled(shuffleModeEnabled: Boolean) = run {
        repo.exec { setOptions(shuffle = shuffleModeEnabled) }
    }

    override fun handleSetRepeatMode(repeatMode: Int) = run {
        val r = when (repeatMode) {
            REPEAT_MODE_ONE -> RepeatMode.ONE
            REPEAT_MODE_ALL -> RepeatMode.ALL
            else -> RepeatMode.OFF
        }
        repo.exec { setOptions(repeat = r) }
    }

    override fun handleIncreaseDeviceVolume(flags: Int) = run { volume("up") }

    override fun handleDecreaseDeviceVolume(flags: Int) = run { volume("down") }

    override fun handleSetDeviceMuted(muted: Boolean, flags: Int) = run {
        // A software volume knows its state; CEC only toggles.
        val known = keys?.level(repo.status.value?.status?.volumeControl) != null
        volume(if (known && !muted) "unmute" else "mute")
    }

    /** An absolute level, only where the player knows its level (software volume, its own volume). */
    override fun handleSetDeviceVolume(deviceVolume: Int, flags: Int) = run {
        if (keys?.level(repo.status.value?.status?.volumeControl) != null) volume(deviceVolume.coerceIn(0, 100).toString())
    }

    /** [cmd] to the player's volume as the volume keys are set, or nothing if they stay with this device. */
    private suspend fun volume(cmd: String) {
        val keys = keys ?: return
        repo.exec { volume(cmd, keys.target) }
    }

    override fun handleRelease() = run { }
}
