package io.github.hofheinz.prmp.data

import androidx.compose.foundation.layout.size
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.FillJob
import io.github.hofheinz.prmp.api.Part
import java.io.IOException
import java.util.Locale
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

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
 * nothing. It ends when another player is operated.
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

    /** Stops the player's job that is being followed, on the player it was started on. */
    @Volatile
    private var stop: (suspend () -> Unit)? = null

    init {
        scope.launch {
            player.server.map { it?.id }.distinctUntilChanged().drop(1).collect {
                cancel()
                _state.value = FillState()
            }
        }
    }

    fun cancel() {
        job?.cancel()
        stop?.let { s -> scope.launch { runCatching { s() } } }
        stop = null
        _state.update { it.copy(running = false) }
    }

    fun start() {
        if (job?.isActive == true) return
        val api = player.api ?: return
        job = scope.launch {
            _state.value = FillState(running = true)
            try {
                if (fill(api)) _state.update { it.copy(finished = true) }
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(error = player.why(e)) }
            }
            stop = null
            _state.update { it.copy(running = false) }
        }
    }

    /** Do it all; false: stopped on the player, e.g. by another device. */
    private suspend fun fill(api: ApiClient): Boolean {
        val parts = player.status.value.parts.orEmpty()
        val tracks = if (settings.state.value.onlineLyrics && Part.MUSIC in parts) api.lyricsMissing() else emptyList()
        _state.update { it.copy(total = tracks.size) }
        if (Part.VIDEOS in parts) {
            try {
                stop = { api.cancelLookupMissing() }
                if (!follow(api.lookupMissing(detailsLanguage()), api::lookupMissingState) { copy(videos = it) }) return false
            } catch (e: ApiException) {
                if (e.code != "downloads_off") throw e
                _state.update { it.copy(downloadsOff = true) }
            }
        }
        // Pictures of artists: the player's job, after the videos'.
        if (Part.MUSIC in parts && Part.DOWNLOADS in parts) {
            stop = { api.cancelArtistImagesMissing() }
            if (!follow(api.artistImagesMissing(), api::artistImagesMissingState) { copy(artists = it) }) return false
        }
        stop = null
        for (t in tracks) {
            val r = lyrics.get(api, t)
            val failed = r is LyricsResult.Missing && r.why == LyricsMissing.OFFLINE_ERROR
            _state.update {
                it.copy(done = it.done + 1, lyrics = it.lyrics + if (r is LyricsResult.Found) 1 else 0, failed = it.failed + if (failed) 1 else 0)
            }
            // Gentle on lrclib.net.
            delay(250)
        }
        return true
    }

    /** Follow a job of the player's from its [first] state on, asking for the [next] ones; false if it was stopped. */
    private suspend fun follow(first: FillJob, next: suspend () -> FillJob, found: FillState.(Int) -> FillState): Boolean {
        val before = _state.value
        var j = first
        while (true) {
            _state.value = before.copy(done = before.done + j.done, total = before.total + j.total, failed = before.failed + j.failed).found(j.found)
            if (!j.running) break
            delay(1000)
            j = next()
        }
        j.error?.let { throw IOException(it) }
        return !j.cancelled
    }
}
