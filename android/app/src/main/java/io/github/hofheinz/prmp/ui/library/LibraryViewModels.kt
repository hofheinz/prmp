package io.github.hofheinz.prmp.ui.library

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.Album
import io.github.hofheinz.prmp.api.AlbumDetail
import io.github.hofheinz.prmp.api.AlbumSort
import io.github.hofheinz.prmp.api.Artist
import io.github.hofheinz.prmp.api.ArtistCandidate
import io.github.hofheinz.prmp.api.ArtistInfo
import io.github.hofheinz.prmp.api.Page
import io.github.hofheinz.prmp.api.SearchResult
import io.github.hofheinz.prmp.api.Track
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.app
import kotlinx.coroutines.FlowPreview
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.debounce
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** A list loaded page by page as the user scrolls. */
data class Paged<T>(val items: List<T> = emptyList(), val total: Int = -1, val loading: Boolean = false, val error: String? = null) {
    val complete get() = total >= 0 && items.size >= total
}

private class Pager<T>(
    private val vm: AndroidViewModel,
    private val load: suspend (offset: Int) -> Page<T>,
) {
    val state = MutableStateFlow(Paged<T>())
    private var job: Job? = null

    fun reset() {
        job?.cancel()
        state.value = Paged()
        more()
    }

    fun more() {
        val s = state.value
        if (s.loading || s.complete || (s.error != null && s.items.isNotEmpty())) return
        state.update { it.copy(loading = true, error = null) }
        job = vm.viewModelScope.launch {
            try {
                val p = load(s.items.size)
                state.update { Paged(it.items + p.items, p.total) }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                state.update { it.copy(loading = false, error = e.message ?: e.toString()) }
            }
        }
    }

    fun retry() {
        state.update { it.copy(error = null) }
        more()
    }

    /** Replace loaded items in place (no reload, the list keeps its place). */
    fun replace(f: (T) -> T) = state.update { it.copy(items = it.items.map(f)) }
}

/** The library's albums (in [sort] order) and artists, paged; reloaded when the library changes. */
class LibraryViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    private val _sort = MutableStateFlow(AlbumSort.ARTIST)
    val sort: StateFlow<AlbumSort> = _sort.asStateFlow()

    private val albumPager = Pager(this) { off -> repo.api!!.albums(off, PAGE, _sort.value) }
    private val artistPager = Pager(this) { off -> repo.api!!.artists(off, PAGE) }
    val albums: StateFlow<Paged<Album>> = albumPager.state.asStateFlow()
    val artists: StateFlow<Paged<Artist>> = artistPager.state.asStateFlow()

    init {
        albumPager.reset()
        artistPager.reset()
        viewModelScope.launch {
            repo.libraryChanged.collect {
                albumPager.reset()
                artistPager.reset()
            }
        }
        // A new or removed picture: that artist's row only.
        viewModelScope.launch {
            repo.artistImageChanged.collect { name ->
                if (name == null) return@collect
                try {
                    val a = repo.api!!.artist(name).artist
                    artistPager.replace { if (it.name == name) a else it }
                } catch (e: Exception) {
                    if (e is kotlinx.coroutines.CancellationException) throw e
                }
            }
        }
    }

    fun setSort(s: AlbumSort) {
        if (s == _sort.value) return
        _sort.value = s
        albumPager.reset()
    }

    fun moreAlbums() = albumPager.more()
    fun moreArtists() = artistPager.more()
    fun retry() {
        albumPager.retry()
        artistPager.retry()
    }
}

/** The artist screen's state besides its albums. */
data class ArtistUi(
    /** The artist with where its picture is from (null: not loaded, or an older player). */
    val info: ArtistInfo? = null,
    /** The player is looking a picture up. */
    val looking: Boolean = false,
    /** Pictures to choose from: null = not asked; loading while [choosing] and null. */
    val candidates: List<ArtistCandidate>? = null,
    val choosing: Boolean = false,
)

/** Albums of one artist, and its picture. */
class ArtistViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val app = application.app
    private val repo = app.repository
    val name: String = handle["name"] ?: ""
    private val pager = Pager(this) { off -> repo.api!!.albums(off, PAGE, AlbumSort.YEAR, artist = name) }
    val albums: StateFlow<Paged<Album>> = pager.state.asStateFlow()
    private val _ui = MutableStateFlow(ArtistUi())
    val ui: StateFlow<ArtistUi> = _ui.asStateFlow()

    init {
        pager.reset()
        loadInfo()
        viewModelScope.launch { repo.artistImageChanged.collect { if (it == null || it == name) loadInfo() } }
        viewModelScope.launch { repo.libraryChanged.collect { loadInfo() } }
    }

    private fun caps() = repo.status.value?.status?.server?.capabilities.orEmpty()

    /** The artist and its picture (older players answer 404: nothing shown). */
    fun loadInfo() {
        viewModelScope.launch {
            try {
                val i = repo.api!!.artist(name)
                _ui.update { it.copy(info = i) }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
            }
        }
    }

    /** The player downloads (the player's switch, [downloads]). */
    private fun downloadsOff(): Boolean = "downloads" !in caps()

    private fun failed(e: Exception) {
        val code = (e as? io.github.hofheinz.prmp.api.ApiException)?.code
        repo.report(
            when (code) {
                "no_picture" -> app.getString(R.string.artist_picture_none)
                "downloads_off" -> app.getString(R.string.artist_picture_downloads_off)
                else -> e.message ?: e.toString()
            },
        )
    }

    /**
     * Have the player download a picture: [mbid] and [file] picked from
     * the candidates, else by the MBID in the tags or the name; several
     * artists of the name open the choice.
     */
    fun lookup(mbid: String? = null, file: String? = null) {
        if (_ui.value.looking) return
        if (downloadsOff()) {
            repo.report(app.getString(R.string.artist_picture_downloads_off))
            return
        }
        _ui.update { it.copy(looking = true, candidates = null, choosing = false) }
        viewModelScope.launch {
            try {
                repo.api!!.lookupArtistImage(name, mbid, file)
                _ui.update { it.copy(looking = false) }
                loadInfo()
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _ui.update { it.copy(looking = false) }
                loadInfo()
                if ((e as? io.github.hofheinz.prmp.api.ApiException)?.code == "ambiguous") choose() else failed(e)
            }
        }
    }

    /** Pictures to choose from (the player finds and keeps small copies). */
    fun choose() {
        if (_ui.value.choosing) return
        if (downloadsOff()) {
            repo.report(app.getString(R.string.artist_picture_downloads_off))
            return
        }
        _ui.update { it.copy(choosing = true, candidates = null) }
        viewModelScope.launch {
            try {
                val c = repo.api!!.artistCandidates(name)
                _ui.update { if (it.choosing) it.copy(candidates = c) else it }
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _ui.update { it.copy(choosing = false) }
                failed(e)
            }
        }
    }

    fun closeChoice() = _ui.update { it.copy(choosing = false, candidates = null) }

    fun removePicture() {
        viewModelScope.launch { if (repo.exec { removeArtistImage(name) }) loadInfo() }
    }

    fun more() = pager.more()
    fun retry() = pager.retry()
}

/** The album screen: the album with its tracks, or an error. */
data class AlbumUi(val detail: AlbumDetail? = null, val error: String? = null)

/** Loads the album of the route's [id]. */
class AlbumViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val id: String = handle["id"] ?: ""
    private val _state = MutableStateFlow(AlbumUi())
    val state: StateFlow<AlbumUi> = _state.asStateFlow()

    init {
        load()
    }

    fun load() {
        _state.value = AlbumUi()
        viewModelScope.launch {
            _state.value = try {
                AlbumUi(repo.api!!.album(id))
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                AlbumUi(error = e.message ?: e.toString())
            }
        }
    }

    fun playAlbum() = repo.addAndPlay { queueAdd(album = id, mode = AddMode.REPLACE) }

    /** Replace the queue with this album and start at track [index]. */
    fun playFrom(index: Int) = repo.addAndPlay(index) { queueAdd(album = id, mode = AddMode.REPLACE) }

    fun shuffle() {
        viewModelScope.launch {
            if (repo.exec { setOptions(shuffle = true) }) playAlbum()
        }
    }
}

/** Searches the library for [query] (300 ms after the last change; blank: no result). */
@OptIn(FlowPreview::class)
class SearchViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val query = MutableStateFlow("")
    private val _result = MutableStateFlow<SearchResult?>(null)
    val result: StateFlow<SearchResult?> = _result.asStateFlow()
    private val _error = MutableStateFlow<String?>(null)
    val error: StateFlow<String?> = _error.asStateFlow()

    init {
        viewModelScope.launch {
            query.debounce(300).distinctUntilChanged().collect { q ->
                if (q.isBlank()) {
                    _result.value = null
                    return@collect
                }
                try {
                    _result.value = repo.api!!.search(q.trim())
                    _error.value = null
                } catch (e: Exception) {
                    if (e is kotlinx.coroutines.CancellationException) throw e
                    _error.value = e.message ?: e.toString()
                }
            }
        }
    }

    /** Insert after the current track and play it, keeping the queue. */
    fun playTrack(t: Track) = repo.addAndPlay { queueAdd(tracks = listOf(t.id), mode = AddMode.NEXT) }
}

private const val PAGE = 200
