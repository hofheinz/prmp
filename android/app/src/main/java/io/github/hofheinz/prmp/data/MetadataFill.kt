package io.github.hofheinz.prmp.data

import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.Locale
import io.github.hofheinz.prmp.api.Part

/** Language for looked-up texts. */
fun detailsLanguage() = if (Locale.getDefault().language == "de") "de" else "en"

/** Progress of [MetadataFiller]: counts of what was found, and [error] if it stopped early. */
data class FillState(
    val running: Boolean = false,
    /** Videos or tracks handled so far, of [total]. */
    val done: Int = 0,
    val total: Int = 0,
    val videos: Int = 0,
    /** Pictures of artists the player downloaded. */
    val artists: Int = 0,
    val lyrics: Int = 0,
    val failed: Int = 0,
    val finished: Boolean = false,
    val error: String? = null,
    /** The library has videos but the player's downloads are switched off. */
    val downloadsOff: Boolean = false,
)

/**
 * Fetches, once and for the whole library, what is still missing on the
 * player: details and posters of videos with an IMDb ID (the player
 * downloads them, in a job of its own, which this follows), pictures of
 * artists without one (the player's job too) and (if lyrics
 * lookups are on) lyrics of tracks nobody looked up yet (fetched here).
 * Everything goes to the player's metadata folder; this device keeps
 * nothing.
 */
class MetadataFiller(
    private val player: PlayerRepository,
    private val lyrics: LyricsRepository,
    private val settings: UiSettings,
    private val scope: CoroutineScope,
) {
    private val _state = MutableStateFlow(FillState())
    val state: StateFlow<FillState> = _state.asStateFlow()
    private var job: Job? = null

    /** The player's job is being followed (and is stopped on cancel). */
    @Volatile
    private var videosRunning = false

    @Volatile
    private var artistsRunning = false

    fun cancel() {
        job?.cancel()
        if (videosRunning) {
            videosRunning = false
            scope.launch { runCatching { player.api?.cancelLookupMissing() } }
        }
        if (artistsRunning) {
            artistsRunning = false
            scope.launch { runCatching { player.api?.cancelArtistImagesMissing() } }
        }
        _state.update { it.copy(running = false) }
    }

    fun start() {
        if (job?.isActive == true) return
        job = scope.launch {
            _state.value = FillState(running = true)
            try {
                val api = player.api ?: throw java.io.IOException("not paired")
                val parts = player.status.value.parts.orEmpty()
                val tracks = if (settings.state.value.onlineLyrics && Part.MUSIC in parts) api.lyricsMissing() else emptyList()
                _state.update { it.copy(total = tracks.size) }
                if (Part.VIDEOS in parts && Part.DOWNLOADS !in parts) {
                    _state.update { it.copy(downloadsOff = true) }
                } else if (Part.VIDEOS in parts) {
                    videosRunning = true
                    var s = try {
                        api.lookupMissing(detailsLanguage())
                    } catch (e: io.github.hofheinz.prmp.api.ApiException) {
                        if (e.code != "downloads_off") throw e
                        _state.update { it.copy(downloadsOff = true) }
                        io.github.hofheinz.prmp.api.VideoFill()
                    }
                    while (true) {
                        _state.update { it.copy(done = s.done, total = s.total + tracks.size, videos = s.found, failed = s.failed) }
                        if (!s.running) break
                        delay(1000)
                        s = api.lookupMissingState()
                    }
                    videosRunning = false
                    s.error?.let { throw java.io.IOException(it) }
                    if (s.cancelled) {
                        _state.update { it.copy(running = false) }
                        return@launch
                    }
                }
                // Pictures of artists: the player's job, after the videos'.
                if (Part.MUSIC in parts && Part.DOWNLOADS in parts) {
                    artistsRunning = true
                    val before = _state.value
                    var a = api.artistImagesMissing()
                    while (true) {
                        _state.update { it.copy(done = before.done + a.done, total = before.total + a.total, artists = a.found, failed = before.failed + a.failed) }
                        if (!a.running) break
                        delay(1000)
                        a = api.artistImagesMissingState()
                    }
                    artistsRunning = false
                    a.error?.let { throw java.io.IOException(it) }
                    if (a.cancelled) {
                        _state.update { it.copy(running = false) }
                        return@launch
                    }
                }
                for (t in tracks) {
                    when (lyrics.get(t)) {
                        is LyricsResult.Found -> _state.update { s -> s.copy(done = s.done + 1, lyrics = s.lyrics + 1) }
                        is LyricsResult.Missing -> _state.update { s -> s.copy(done = s.done + 1) }
                    }
                    // Gentle on lrclib.net.
                    delay(250)
                }
                _state.update { it.copy(running = false, finished = true) }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                videosRunning = false
                artistsRunning = false
                _state.update { it.copy(running = false, error = e.message ?: e.toString()) }
            }
        }
    }
}
