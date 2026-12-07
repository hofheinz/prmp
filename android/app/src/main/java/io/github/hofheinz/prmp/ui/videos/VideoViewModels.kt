package io.github.hofheinz.prmp.ui.videos

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.DiscTitles
import io.github.hofheinz.prmp.api.EpisodeInfo
import io.github.hofheinz.prmp.api.Video
import io.github.hofheinz.prmp.api.VideoDetails
import io.github.hofheinz.prmp.api.VideoInfo
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.MovieLookup
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.Locale

data class VideosUi(val videos: List<Video> = emptyList(), val loading: Boolean = true, val scanning: Boolean = false, val error: String? = null)

class VideosViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    private val _state = MutableStateFlow(VideosUi())
    val state: StateFlow<VideosUi> = _state.asStateFlow()
    private val _sort = MutableStateFlow("title")
    val sort: StateFlow<String> = _sort.asStateFlow()

    init {
        load()
        viewModelScope.launch { repo.videosChanged.collect { load(quiet = true) } }
    }

    fun setSort(s: String) {
        _sort.value = s
        load()
    }

    fun load(quiet: Boolean = false) {
        if (!quiet) _state.update { it.copy(loading = true, error = null) }
        viewModelScope.launch {
            try {
                val l = repo.api!!.videos(_sort.value)
                _state.value = VideosUi(l.videos, loading = false, scanning = l.scanning)
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(loading = false, error = e.message ?: e.toString()) }
            }
        }
    }

    fun rescan() {
        viewModelScope.launch {
            if (repo.exec { rescanVideos() }) _state.update { it.copy(scanning = true) }
        }
    }
}

data class VideoUi(
    val info: VideoInfo? = null,
    val error: String? = null,
    /** A lookup is running. */
    val looking: Boolean = false,
    /** Bumped when a new poster was stored, so the image reloads. */
    val posterVersion: Long = 0,
    /** The titles of a disc of a series. */
    val titles: DiscTitles? = null,
    val titlesLoading: Boolean = false,
    /** Search by title (for a disc without an IMDb ID): running, and what was found. */
    val searching: Boolean = false,
    val hits: List<MovieLookup.Hit>? = null,
)

class VideoViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val app = application.app
    private val repo = app.repository
    val id: Long = handle["id"] ?: 0L
    private val _state = MutableStateFlow(VideoUi())
    val state: StateFlow<VideoUi> = _state.asStateFlow()

    init {
        load()
        viewModelScope.launch { repo.videosChanged.collect { load() } }
    }

    fun load() {
        viewModelScope.launch {
            try {
                val info = repo.api!!.video(id)
                _state.update { it.copy(info = info, error = null) }
                if (info.video.series || _state.value.titles != null) loadTitles()
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(error = e.message ?: e.toString()) }
            }
        }
    }

    private suspend fun loadTitles() {
        if (_state.value.titles == null) _state.update { it.copy(titlesLoading = true) }
        try {
            val t = repo.api!!.videoTitles(id)
            _state.update { it.copy(titles = t, titlesLoading = false) }
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            _state.update { it.copy(titlesLoading = false) }
        }
    }

    private fun lang() = if (Locale.getDefault().language == "de") "de" else "en"

    /** Search Wikidata by title; the user then picks one of [VideoUi.hits]. */
    fun search(query: String) {
        if (_state.value.searching) return
        _state.update { it.copy(searching = true, hits = null) }
        viewModelScope.launch {
            try {
                val hits = app.movies.search(query, lang())
                _state.update { it.copy(searching = false, hits = hits) }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(searching = false, hits = emptyList()) }
                repo.report(e.message ?: e.toString())
            }
        }
    }

    fun clearSearch() = _state.update { it.copy(hits = null) }

    /**
     * Look the film (or series) up by its IMDb ID: the disc's, else [picked]
     * (from a title search), else the one found before. The player stores
     * what was found.
     */
    fun lookup(picked: String? = null) {
        val video = _state.value.info?.video ?: return
        val imdb = picked ?: video.imdb ?: _state.value.info?.details?.imdb ?: return
        if (_state.value.looking) return
        _state.update { it.copy(looking = true, hits = null) }
        viewModelScope.launch {
            try {
                val lang = lang()
                val (details, poster) = if (video.series) seriesLookup(video, imdb, lang) else app.movies.lookup(imdb, lang)
                val api = repo.api!!
                api.putVideoDetails(id, details)
                // A poster is added, not replaced, unless a different pick corrects an earlier one.
                val hadPoster = _state.value.info?.video?.hasPoster == true
                val correcting = picked != null && _state.value.info?.details?.imdb.let { it != null && it != picked }
                if (poster != null && (!hadPoster || correcting)) api.putPoster(id, poster.bytes, poster.mime)
                _state.update { it.copy(looking = false, posterVersion = it.posterVersion + 1) }
                load()
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(looking = false) }
                val msg = if (e is MovieLookup.NotFound) app.getString(R.string.video_not_found) else e.message ?: e.toString()
                repo.report(msg)
            }
        }
    }

    /** Wikidata for the series, TVmaze for its episodes: either may know it. */
    private suspend fun seriesLookup(video: Video, imdb: String, lang: String): Pair<VideoDetails, io.github.hofheinz.prmp.data.PosterImage?> {
        val seasons = runCatching { repo.api!!.videos().videos.filter { it.seriesKey == video.seriesKey }.mapNotNull { it.season }.toSet() }
            .getOrDefault(setOfNotNull(video.season))
        val wiki = runCatching { app.movies.lookup(imdb, lang) }
        val episodes: Result<List<EpisodeInfo>> = runCatching { app.movies.episodes(imdb, seasons) }
        if (wiki.isFailure && episodes.isFailure) throw wiki.exceptionOrNull()!!
        val (details, poster) = wiki.getOrNull() ?: (VideoDetails(source = "tvmaze") to null)
        return details.copy(imdb = imdb, episodes = episodes.getOrDefault(emptyList())) to poster
    }

    fun clearDetails() {
        viewModelScope.launch { if (repo.exec { deleteVideoDetails(id) }) load() }
    }

    fun resetState() {
        viewModelScope.launch { if (repo.exec { resetVideo(id) }) load() }
    }

    fun play(resume: Boolean, title: Long? = null) = repo.startCommand { force -> playVideo(id, resume, title, force) }

    /** Forget where one title stopped and that it was watched. */
    fun resetTitle(title: Long) {
        viewModelScope.launch { if (repo.exec { resetVideo(id, title) }) load() }
    }

    /** Number the episodes from [first]; null counts them again. */
    /** A film disc's titles, on demand (a Blu-ray is opened to read them). */
    fun showTitles() {
        if (_state.value.titlesLoading) return
        viewModelScope.launch { loadTitles() }
    }

    /** Play [title] by default on this film disc; null: the player's guess again. */
    fun setMainTitle(title: Long?) {
        viewModelScope.launch {
            try {
                val t = repo.api!!.setMainTitle(id, title)
                _state.update { it.copy(titles = t) }
            } catch (e: io.github.hofheinz.prmp.api.ApiException) {
                repo.report(e)
            } catch (e: java.io.IOException) {
                repo.report(e.message ?: e.toString())
            }
        }
    }

    fun setFirstEpisode(first: Int?) {
        viewModelScope.launch {
            try {
                val t = repo.api!!.setFirstEpisode(id, first)
                _state.update { it.copy(titles = t) }
            } catch (e: io.github.hofheinz.prmp.api.ApiException) {
                repo.report(e)
            } catch (e: java.io.IOException) {
                repo.report(e.message ?: e.toString())
            }
        }
    }
}

data class SeriesUi(
    val discs: List<Video> = emptyList(),
    val details: VideoDetails? = null,
    val titles: Map<Long, DiscTitles> = emptyMap(),
    val loading: Boolean = true,
    val error: String? = null,
)

/** All discs of one series ([Video.seriesKey]). */
class SeriesViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val key: String = handle["key"] ?: ""
    private val _state = MutableStateFlow(SeriesUi())
    val state: StateFlow<SeriesUi> = _state.asStateFlow()

    init {
        load()
        viewModelScope.launch { repo.videosChanged.collect { load() } }
    }

    fun load() {
        viewModelScope.launch {
            try {
                val api = repo.api!!
                val discs = api.videos().videos.filter { it.series && it.seriesKey == key }
                    .sortedWith(compareBy({ it.season ?: 0 }, { it.disc ?: 0 }))
                _state.update { it.copy(discs = discs, loading = false, error = null) }
                discs.firstOrNull()?.let { d -> _state.update { it.copy(details = api.video(d.id).details) } }
                // DVDs are read quickly; Blu-rays only if already known.
                for (d in discs.filter { it.kind == "dvd" }) {
                    val t = runCatching { api.videoTitles(d.id) }.getOrNull() ?: continue
                    _state.update { it.copy(titles = it.titles + (d.id to t)) }
                }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(loading = false, error = e.message ?: e.toString()) }
            }
        }
    }
}
