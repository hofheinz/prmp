package io.github.hofheinz.prmp.ui.videos

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.DiscTitles
import io.github.hofheinz.prmp.api.Video
import io.github.hofheinz.prmp.api.VideoDetails
import io.github.hofheinz.prmp.api.VideoHit
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.Lookup
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.detailsLanguage
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** The orders of the films, as the player ([wire]) and the menu ([label]) name them. */
enum class VideoSort(val wire: String, val label: Int) {
    TITLE("title", R.string.sort_title),
    YEAR("year", R.string.sort_year),
    ADDED("added", R.string.sort_added),
}

/** Does [load] again whenever videos change: not all at once, as looking up all details changes one after another. */
private fun AndroidViewModel.whenVideosChange(repo: PlayerRepository, load: suspend () -> Unit) {
    viewModelScope.launch {
        repo.videosChanged.conflate().collect {
            load()
            delay(500)
        }
    }
}

/** Play video [id] from where it was left ([resume]) or from the start; [title] picks a title of its disc. */
private fun PlayerRepository.playFilm(id: Long, resume: Boolean, title: Long? = null) =
    startCommand { force -> playVideo(id, resume, title, force) }

/** The library of films and series in the order of [sort]. */
class VideosViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    private val _sort = MutableStateFlow(VideoSort.TITLE)
    val sort: StateFlow<VideoSort> = _sort.asStateFlow()
    private val library = Loader(repo, viewModelScope) { videos(_sort.value.wire) }
    val state = library.state

    /** The video of the library that plays (null: none). */
    val playing: Flow<Long?> = repo.status.map { s -> s?.status?.video?.let { v -> v.id.takeIf(v::isVideo) } }.distinctUntilChanged()

    init {
        library.load()
        whenVideosChange(repo) { library.refresh() }
    }

    fun setSort(s: VideoSort) {
        _sort.value = s
        library.load()
    }

    fun retry() = library.retry()

    /** Have the player look through its video folder again. */
    fun rescan() {
        viewModelScope.launch { if (repo.exec { rescanVideos() }) library.change { it.copy(scanning = true) } }
    }

    fun play(id: Long, resume: Boolean) = repo.playFilm(id, resume)

    fun reset(id: Long) = repo.command { resetVideo(id) }
}

/** One video (the route's id) with its details and the titles of its disc. */
class VideoViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    private val id: Long = handle["id"] ?: 0L
    private val film = Loader(repo, viewModelScope) { video(id) }
    val state = film.state
    private val disc = Loader(repo, viewModelScope) { videoTitles(id) }
    val titles = disc.state
    private val search = Lookup<String, List<VideoHit>>(repo, viewModelScope) { searchVideoDetails(it, detailsLanguage()) }

    /** The films found in Wikidata, for the user to pick one. */
    val hits = search.state
    private val _looking = MutableStateFlow(false)

    /** The player is looking up the details. */
    val looking: StateFlow<Boolean> = _looking.asStateFlow()

    init {
        film.load()
        whenVideosChange(repo) { refresh() }
        // The episodes of a series belong to its page; the titles of a film
        // are read when asked for.
        viewModelScope.launch {
            state.first { it.value?.video?.series == true }
            showTitles()
        }
    }

    private suspend fun refresh() {
        film.refresh()
        if (disc.used) disc.refresh()
    }

    fun retry() = film.retry()

    /** Read the titles of the disc, if that has not been done. */
    fun showTitles() {
        if (!disc.used) disc.load()
    }

    fun retryTitles() = disc.retry()

    fun search(query: String) = search.find(query.trim().ifEmpty { null })

    fun retrySearch() = search.retry()

    fun clearSearch() = search.find(null)

    /**
     * Have the player look the film or series up: by the IMDb ID [picked]
     * from a search, else by the one of the disc, or the one found before.
     */
    fun lookup(picked: String? = null) {
        if (_looking.value) return
        _looking.value = true
        viewModelScope.launch {
            try {
                if (repo.exec { lookupVideo(id, picked, detailsLanguage()) }) refresh()
            } finally {
                _looking.value = false
            }
        }
    }

    fun clearDetails() = repo.command { deleteVideoDetails(id) }

    fun play(resume: Boolean, title: Long? = null) = repo.playFilm(id, resume, title)

    /** Forget where the video, or one [title] of it, stopped and that it was watched. */
    fun reset(title: Long? = null) = repo.command { resetVideo(id, title) }

    /** Change something about the titles; the player answers with them as they are then. */
    private fun change(block: suspend ApiClient.() -> DiscTitles) {
        viewModelScope.launch { repo.ask(block)?.let(disc::show) }
    }

    /** Play [title] by default on this film disc; null: the player's guess again. */
    fun setMainTitle(title: Long?) = change { setMainTitle(id, title) }

    /** Set the episode number of [title] (0: not an episode; null: counted), of [season] if not the disc's. */
    fun setTitleEpisode(title: Long, episode: Int?, season: Int?, count: Int) = change { setTitleEpisode(id, title, episode, season, count) }

    /** Name [title]; null: the name from the episode guide. */
    fun setTitleName(title: Long, name: String?) = change { setTitleName(id, title, name) }

    /** Number the episodes from [first]; null counts them again. */
    fun setFirstEpisode(first: Int?) = change { setFirstEpisode(id, first) }
}

/** The videos of one entry, in order. No data class: each answer of the player is a new one, as the titles of the same discs may have changed. */
class SeriesDiscs(val discs: List<Video>)

/** What is known of a series beyond its discs: the details, and the titles of the discs read so far. */
data class SeriesMore(val details: VideoDetails? = null, val titles: Map<Long, DiscTitles> = emptyMap())

/** The videos of one entry of the library ([Video.groupKey]): a series' discs, a film's discs or copies. */
class SeriesViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    private val key: String = handle["key"] ?: ""
    private val group = Loader(repo, viewModelScope) { SeriesDiscs(sortDiscs(videos().videos.filter { it.groupKey == key })) }
    val state = group.state
    private val _more = MutableStateFlow(SeriesMore())
    val more: StateFlow<SeriesMore> = _more.asStateFlow()

    init {
        group.load()
        whenVideosChange(repo) { group.refresh() }
        viewModelScope.launch { state.collectLatest { s -> s.value?.discs?.let { loadMore(it) } } }
    }

    fun retry() = group.retry()

    fun play(id: Long, resume: Boolean) = repo.playFilm(id, resume)

    fun reset(id: Long) = repo.command { resetVideo(id) }

    private suspend fun loadMore(discs: List<Video>) {
        val first = discs.firstOrNull() ?: return
        val details = quietly { video(first.id).details }
        _more.update { it.copy(details = details) }
        // DVDs are read quickly; a Blu-ray may have to be opened, so it is left to its own page.
        for (d in discs.filter { it.series && it.kind == "dvd" }) {
            val t = quietly { videoTitles(d.id) } ?: continue
            _more.update { it.copy(titles = it.titles + (d.id to t)) }
        }
    }

    /** What [block] answers; null if it fails: the discs are shown without it. */
    private suspend fun <T> quietly(block: suspend ApiClient.() -> T): T? = try {
        repo.api?.block()
    } catch (e: CancellationException) {
        throw e
    } catch (_: Exception) {
        null
    }
}
