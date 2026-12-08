package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.api.EpisodeInfo
import io.github.hofheinz.prmp.api.Video
import io.github.hofheinz.prmp.api.VideoDetails
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.Locale

/** Language for looked-up texts. */
fun detailsLanguage() = if (Locale.getDefault().language == "de") "de" else "en"

/**
 * Look a film or series up by IMDb ID (Wikidata, Wikipedia; TVmaze for a
 * series' episodes) and store the result and poster on the player, where
 * every device reads it. [all]: the library, for a series' seasons.
 */
suspend fun fetchVideoDetails(
    movies: MovieLookup,
    player: PlayerRepository,
    video: Video,
    imdb: String,
    all: List<Video>,
    putPoster: Boolean,
): VideoDetails {
    val lang = detailsLanguage()
    val (details, poster) = if (video.series) {
        val seasons = all.filter { it.seriesKey == video.seriesKey }.mapNotNull { it.season }.toSet().ifEmpty { setOfNotNull(video.season) }
        val wiki = runCatching { movies.lookup(imdb, lang) }
        val episodes: Result<List<EpisodeInfo>> = runCatching { movies.episodes(imdb, seasons) }
        if (wiki.isFailure && episodes.isFailure) throw wiki.exceptionOrNull()!!
        val (d, p) = wiki.getOrNull() ?: (VideoDetails(source = "tvmaze") to null)
        d.copy(imdb = imdb, episodes = episodes.getOrDefault(emptyList())) to p
    } else {
        movies.lookup(imdb, lang)
    }
    val api = player.api ?: throw java.io.IOException("not paired")
    api.putVideoDetails(video.id, details)
    if (poster != null && putPoster) api.putPoster(video.id, poster.bytes, poster.mime)
    return details
}

data class FillState(
    val running: Boolean = false,
    /** Videos or tracks handled so far, of [total]. */
    val done: Int = 0,
    val total: Int = 0,
    val videos: Int = 0,
    val lyrics: Int = 0,
    val failed: Int = 0,
    val finished: Boolean = false,
    val error: String? = null,
)

/**
 * Fetches, once and for the whole library, what is still missing on the
 * player: details and posters of videos with an IMDb ID and (if lyrics
 * lookups are on) lyrics of tracks nobody looked up yet. Everything goes to
 * the player's metadata folder; this device keeps nothing.
 */
class MetadataFiller(
    private val player: PlayerRepository,
    private val movies: MovieLookup,
    private val lyrics: LyricsRepository,
    private val settings: UiSettings,
    private val scope: CoroutineScope,
) {
    private val _state = MutableStateFlow(FillState())
    val state: StateFlow<FillState> = _state.asStateFlow()
    private var job: Job? = null

    fun cancel() {
        job?.cancel()
        _state.update { it.copy(running = false) }
    }

    fun start() {
        if (job?.isActive == true) return
        job = scope.launch {
            _state.value = FillState(running = true)
            try {
                val api = player.api ?: throw java.io.IOException("not paired")
                val caps = player.status.value?.status?.server?.capabilities.orEmpty()
                val all = if ("video" in caps) api.videos().videos else emptyList()
                // One lookup per film or series (discs of a series share it).
                val videos = all.filter { it.imdb != null && !it.hasDetails }.distinctBy { it.seriesKey }
                val tracks = if (settings.state.value.onlineLyrics && "lyrics" in caps) api.lyricsMissing() else emptyList()
                _state.update { it.copy(total = videos.size + tracks.size) }
                for (v in videos) {
                    val ok = runCatching { fetchVideoDetails(movies, player, v, v.imdb!!, all, putPoster = !v.hasPoster) }
                    if (ok.exceptionOrNull() is kotlinx.coroutines.CancellationException) throw ok.exceptionOrNull()!!
                    _state.update { s -> if (ok.isSuccess) s.copy(done = s.done + 1, videos = s.videos + 1) else s.copy(done = s.done + 1, failed = s.failed + 1) }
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
                _state.update { it.copy(running = false, error = e.message ?: e.toString()) }
            }
        }
    }
}
