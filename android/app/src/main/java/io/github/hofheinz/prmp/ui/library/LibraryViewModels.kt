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
import io.github.hofheinz.prmp.api.Page
import io.github.hofheinz.prmp.api.SearchResult
import io.github.hofheinz.prmp.api.Track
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
}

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

/** Albums of one artist. */
class ArtistViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val name: String = handle["name"] ?: ""
    private val pager = Pager(this) { off -> repo.api!!.albums(off, PAGE, AlbumSort.YEAR, artist = name) }
    val albums: StateFlow<Paged<Album>> = pager.state.asStateFlow()

    init {
        pager.reset()
    }

    fun more() = pager.more()
    fun retry() = pager.retry()
}

data class AlbumUi(val detail: AlbumDetail? = null, val error: String? = null)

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
    fun addAlbum(mode: AddMode) = repo.command { queueAdd(album = id, mode = mode) }

    /** Replace the queue with this album and start at track [index]. */
    fun playFrom(index: Int) = repo.addAndPlay(index) { queueAdd(album = id, mode = AddMode.REPLACE) }

    fun addTrack(t: Track, mode: AddMode) = repo.command { queueAdd(tracks = listOf(t.id), mode = mode) }
}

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
    fun addTrack(t: Track, mode: AddMode) = repo.command { queueAdd(tracks = listOf(t.id), mode = mode) }
}

private const val PAGE = 200
