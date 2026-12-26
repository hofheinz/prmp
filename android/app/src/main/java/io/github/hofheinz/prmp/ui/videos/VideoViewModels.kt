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
import io.github.hofheinz.prmp.api.VideoHit
import io.github.hofheinz.prmp.api.VideoInfo
import io.github.hofheinz.prmp.app
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.util.Locale

/** The video library, while loading or scanning, or an error. */
data class VideosUi(val videos: List<Video> = emptyList(), val loading: Boolean = true, val scanning: Boolean = false, val error: String? = null)

/** Loads the video library in [sort] order (title, year or added); rescans it on request. */
class VideosViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    private val _state = MutableStateFlow(VideosUi())
    val state: StateFlow<VideosUi> = _state.asStateFlow()
    private val _sort = MutableStateFlow("title")
    val sort: StateFlow<String> = _sort.asStateFlow()

    init {
        load()
        // One after the other: looking up details changes one video after another.
        viewModelScope.launch {
            repo.videosChanged.conflate().collect {
                fetch()
                delay(500)
            }
        }
    }

    fun setSort(s: String) {
        _sort.value = s
        load()
    }

    fun load(quiet: Boolean = false) {
        if (!quiet) _state.update { it.copy(loading = true, error = null) }
        viewModelScope.launch { fetch() }
    }

    private suspend fun fetch() {
        try {
            val l = repo.api!!.videos(_sort.value)
            _state.value = VideosUi(l.videos, loading = false, scanning = l.scanning)
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            _state.update { it.copy(loading = false, error = e.message ?: e.toString()) }
        }
    }

    fun rescan() {
        viewModelScope.launch {
            if (repo.exec { rescanVideos() }) _state.update { it.copy(scanning = true) }
        }
    }
}

/** One video's screen: the video with its details, a disc's titles, a lookup or title search in progress. */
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
    val hits: List<VideoHit>? = null,
)

/** One video (the route's [id]): plays it, looks up details, and sets the titles' roles, episodes and names. */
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

    /** The player downloads details (0.6.14 on, unless switched off there). */
    private fun downloadsOff(): Boolean =
        repo.status.value?.status?.server?.capabilities?.let { "downloads" !in it } == true

    /** A failed lookup or search, in words. */
    private fun lookupMessage(e: Exception): String = when ((e as? io.github.hofheinz.prmp.api.ApiException)?.code) {
        "not_in_wikidata" -> app.getString(R.string.video_not_found)
        "downloads_off" -> app.getString(R.string.video_downloads_off)
        else -> e.message ?: e.toString()
    }

    /** Search Wikidata by title (the player does); the user then picks one of [VideoUi.hits]. */
    fun search(query: String) {
        if (_state.value.searching) return
        if (downloadsOff()) {
            _state.update { it.copy(hits = emptyList()) }
            repo.report(app.getString(R.string.video_downloads_off))
            return
        }
        _state.update { it.copy(searching = true, hits = null) }
        viewModelScope.launch {
            try {
                val hits = repo.api!!.searchVideoDetails(query, lang())
                _state.update { it.copy(searching = false, hits = hits) }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(searching = false, hits = emptyList()) }
                repo.report(lookupMessage(e))
            }
        }
    }

    fun clearSearch() = _state.update { it.copy(hits = null) }

    /**
     * Have the player look the film (or series) up by its IMDb ID: [picked]
     * (from a title search), else the disc's, else the one found before.
     * The player stores what was found (a poster is added, not replaced,
     * unless a different pick corrects an earlier one).
     */
    fun lookup(picked: String? = null) {
        val video = _state.value.info?.video ?: return
        if (picked == null && video.imdb == null && _state.value.info?.details?.imdb == null) return
        if (_state.value.looking) return
        if (downloadsOff()) {
            repo.report(app.getString(R.string.video_downloads_off))
            return
        }
        _state.update { it.copy(looking = true, hits = null) }
        viewModelScope.launch {
            try {
                repo.api!!.lookupVideo(video.id, picked, lang())
                _state.update { it.copy(looking = false, posterVersion = it.posterVersion + 1) }
                load()
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(looking = false) }
                repo.report(lookupMessage(e))
            }
        }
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

    /** The player keeps episode numbers per title (0.6.9 on). */
    val titleEpisodes: Boolean get() = "title_episodes" in repo.status.value?.status?.server?.capabilities.orEmpty()

    /** The player keeps episodes of other seasons and metadata files (0.6.11 on). */
    val metadataFiles: Boolean get() = "metadata_files" in repo.status.value?.status?.server?.capabilities.orEmpty()

    /** Set the episode number of [title] (0: not an episode; null: counted), of [season] if not the disc's. */
    fun setTitleEpisode(title: Long, episode: Int?, season: Int? = null, count: Int = 1) {
        viewModelScope.launch {
            try {
                val t = repo.api!!.setTitleEpisode(id, title, episode, season, count)
                _state.update { it.copy(titles = t) }
            } catch (e: io.github.hofheinz.prmp.api.ApiException) {
                repo.report(e)
            } catch (e: java.io.IOException) {
                repo.report(e.message ?: e.toString())
            }
        }
    }

    /** The player names titles and takes titles holding several episodes (0.7.3 on). */
    val titleNames: Boolean get() = "title_names" in repo.status.value?.status?.server?.capabilities.orEmpty()

    /** Name [title]; null: the name from the episode guide. */
    fun setTitleName(title: Long, name: String?) {
        viewModelScope.launch {
            try {
                val t = repo.api!!.setTitleName(id, title, name)
                _state.update { it.copy(titles = t) }
            } catch (e: io.github.hofheinz.prmp.api.ApiException) {
                repo.report(e)
            } catch (e: java.io.IOException) {
                repo.report(e.message ?: e.toString())
            }
        }
    }

    /** Number the episodes from [first]; null counts them again. */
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

/** The discs of one library entry, the details of the first, and the titles of those read so far. */
data class SeriesUi(
    val discs: List<Video> = emptyList(),
    val details: VideoDetails? = null,
    val titles: Map<Long, DiscTitles> = emptyMap(),
    val loading: Boolean = true,
    val error: String? = null,
)

/** All videos of one library entry ([Video.groupKey]): a series' discs, a film's discs or copies. */
class SeriesViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val key: String = handle["key"] ?: ""
    private val _state = MutableStateFlow(SeriesUi())
    val state: StateFlow<SeriesUi> = _state.asStateFlow()

    init {
        load()
        viewModelScope.launch {
            repo.videosChanged.conflate().collect {
                fetch()
                delay(500)
            }
        }
    }

    fun load() {
        viewModelScope.launch { fetch() }
    }

    private suspend fun fetch() {
        try {
            val api = repo.api!!
            val discs = sortDiscs(api.videos().videos.filter { it.groupKey == key })
            _state.update { it.copy(discs = discs, loading = false, error = null) }
            discs.firstOrNull()?.let { d -> _state.update { it.copy(details = api.video(d.id).details) } }
            // DVDs are read quickly; Blu-rays only if already known.
            for (d in discs.filter { it.series && it.kind == "dvd" }) {
                val t = runCatching { api.videoTitles(d.id) }.getOrNull() ?: continue
                _state.update { it.copy(titles = it.titles + (d.id to t)) }
            }
        } catch (e: Exception) {
            if (e is kotlinx.coroutines.CancellationException) throw e
            _state.update { it.copy(loading = false, error = e.message ?: e.toString()) }
        }
    }
}
