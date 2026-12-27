package io.github.hofheinz.prmp.ui.library

import android.app.Application
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Album
import io.github.hofheinz.prmp.api.AlbumDetail
import io.github.hofheinz.prmp.api.AlbumSort
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.Artist
import io.github.hofheinz.prmp.api.ArtistCandidate
import io.github.hofheinz.prmp.api.ArtistInfo
import io.github.hofheinz.prmp.api.Page
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.api.SearchResult
import io.github.hofheinz.prmp.app
import io.github.hofheinz.prmp.data.Connection
import io.github.hofheinz.prmp.data.Found
import io.github.hofheinz.prmp.data.Loaded
import io.github.hofheinz.prmp.data.Loader
import io.github.hofheinz.prmp.data.Lookup
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.has
import io.github.hofheinz.prmp.ui.playAlbum
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** A list loaded page by page as the user scrolls: [items] so far, after [read] of the player's [total] (-1: not known yet). */
data class Paged<T>(
    val items: List<T> = emptyList(),
    val total: Int = -1,
    val read: Int = 0,
    val loading: Boolean = false,
    val error: String? = null,
) {
    val complete get() = total >= 0 && read >= total
}

/** Loads a [Paged] list by [load], for as long as [scope] lives; [key] tells its items apart. */
class Pager<T>(
    private val repo: PlayerRepository,
    private val scope: CoroutineScope,
    private val key: (T) -> Any,
    private val load: suspend ApiClient.(offset: Int) -> Page<T>,
) {
    private val _state = MutableStateFlow(Paged<T>())
    val state: StateFlow<Paged<T>> = _state.asStateFlow()
    private var job: Job? = null

    init {
        scope.launch { repo.connection.collect { if (it == Connection.CONNECTED && _state.value.error != null) retry() } }
    }

    /** From the beginning, e.g. in another order. */
    fun reset() {
        job?.cancel()
        _state.value = Paged()
        more()
    }

    /** The next page, unless there is none, or one is on its way or has failed. */
    fun more() {
        val s = _state.value
        if (s.loading || s.complete || s.error != null) return
        read(s, 1)
    }

    fun retry() {
        _state.update { it.copy(error = null) }
        more()
    }

    /** As far as it is loaded once more; the list stays meanwhile, and keeps its place. */
    fun reload() {
        val pages = (_state.value.read + PAGE - 1) / PAGE
        if (pages == 0) return reset()
        job?.cancel()
        read(Paged(), pages)
    }

    /** Reads [pages] on from [start] and shows them. */
    private fun read(start: Paged<T>, pages: Int) {
        val api = repo.api ?: return
        _state.update { it.copy(loading = true, error = null) }
        job = scope.launch {
            try {
                var s = start
                for (i in 1..pages) {
                    if (s.complete) break
                    val p = api.load(s.read)
                    // One that moved to this page since the last one was read is there already.
                    s = Paged((s.items + p.items).distinctBy(key), if (p.items.isEmpty()) s.read else p.total, s.read + p.items.size)
                }
                _state.value = s
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.update { it.copy(loading = false, error = repo.why(e)) }
            }
        }
    }

    /** Replace items in place. */
    fun replace(f: (T) -> T) = _state.update { it.copy(items = it.items.map(f)) }
}

/** The library's albums (in [sort] order) and artists; loaded again when the library changes. */
class LibraryViewModel(application: Application) : AndroidViewModel(application) {
    private val repo = application.app.repository
    private val _sort = MutableStateFlow(AlbumSort.ARTIST)
    val sort: StateFlow<AlbumSort> = _sort.asStateFlow()

    val albums = Pager(repo, viewModelScope, Album::id) { off -> albums(off, PAGE, _sort.value) }
    val artists = Pager(repo, viewModelScope, Artist::name) { off -> artists(off, PAGE) }

    init {
        albums.reset()
        artists.reset()
        viewModelScope.launch {
            repo.libraryChanged.collect {
                albums.reload()
                artists.reload()
            }
        }
        // A new or removed picture: that artist's row only.
        viewModelScope.launch {
            repo.artistImageChanged.collect { name ->
                val api = repo.api
                if (name == null || api == null) return@collect
                try {
                    val a = api.artist(name).artist
                    artists.replace { if (it.name == name) a else it }
                } catch (e: CancellationException) {
                    throw e
                } catch (_: Exception) {
                    // The old picture stays until the list is loaded again.
                }
            }
        }
    }

    fun setSort(s: AlbumSort) {
        if (s == _sort.value) return
        _sort.value = s
        albums.reset()
    }
}

/** What the artist screen does with the artist's picture. */
data class PictureUi(
    /** The player is looking one up. */
    val looking: Boolean = false,
    /** Pictures to choose from are asked for: [candidates] (null: on their way). */
    val choosing: Boolean = false,
    val candidates: List<ArtistCandidate>? = null,
)

/** An artist: the albums, and the picture. */
class ArtistViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val name: String = handle["name"] ?: ""
    val albums = Pager(repo, viewModelScope, Album::id) { off -> albums(off, PAGE, AlbumSort.YEAR, artist = name) }

    /** The artist and where the picture is from. */
    private val loader = Loader(repo, viewModelScope) { artist(name) }
    val info: StateFlow<Loaded<ArtistInfo>> = loader.state
    private val _picture = MutableStateFlow(PictureUi())
    val picture: StateFlow<PictureUi> = _picture.asStateFlow()

    init {
        albums.reset()
        loader.load()
        viewModelScope.launch { repo.artistImageChanged.collect { if (it == null || it == name) loader.load() } }
        viewModelScope.launch {
            repo.libraryChanged.collect {
                albums.reload()
                loader.load()
            }
        }
    }

    /** Whether the player downloads anything; if not, that is said. */
    private fun downloads(): Boolean = repo.status.value.has(Part.DOWNLOADS).also { if (!it) repo.message(R.string.artist_picture_downloads_off) }

    /**
     * Have the player download a picture: [mbid] and [file] picked from
     * the candidates, else by the MBID in the tags or the name; several
     * artists of the name open the choice.
     */
    fun lookup(mbid: String? = null, file: String? = null) {
        if (_picture.value.looking || !downloads()) return
        _picture.value = PictureUi(looking = true)
        viewModelScope.launch {
            var several = false
            try {
                repo.api?.lookupArtistImage(name, mbid, file)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                several = (e as? ApiException)?.code == "ambiguous"
                if (!several) repo.report(e)
            }
            _picture.value = PictureUi()
            loader.load()
            if (several) choose()
        }
    }

    /** Pictures to choose from (the player finds and keeps small copies). */
    fun choose() {
        if (_picture.value.choosing || !downloads()) return
        _picture.value = PictureUi(choosing = true)
        viewModelScope.launch {
            val found = repo.ask { artistCandidates(name) }
            _picture.update { if (!it.choosing) it else if (found == null) PictureUi() else it.copy(candidates = found) }
        }
    }

    fun closeChoice() {
        _picture.value = PictureUi()
    }

    fun removePicture() {
        viewModelScope.launch { if (repo.exec { removeArtistImage(name) }) loader.load() }
    }
}

/** Loads the album of the route's [id], again when the library changes. */
class AlbumViewModel(application: Application, handle: SavedStateHandle) : AndroidViewModel(application) {
    private val repo = application.app.repository
    val id: String = handle["id"] ?: ""
    private val loader = Loader(repo, viewModelScope) { album(id) }
    val state: StateFlow<Loaded<AlbumDetail>> = loader.state

    init {
        loader.load()
        viewModelScope.launch { repo.libraryChanged.collect { loader.load() } }
    }

    fun retry() = loader.retry()

    /** Replace the queue with this album and start at track [index]. */
    fun play(index: Int = 0) = repo.playAlbum(id, index)

    fun shuffle() {
        viewModelScope.launch { if (repo.exec { setOptions(shuffle = true) }) play() }
    }
}

/** Searches the library while somebody types. */
class SearchViewModel(application: Application) : AndroidViewModel(application) {
    private val lookup = Lookup(application.app.repository, viewModelScope) { q: String -> search(q) }
    val found: StateFlow<Found<String, SearchResult>> = lookup.state

    /** What is in the field. */
    var query by mutableStateOf("")
        private set

    fun type(text: String) {
        query = text
        val q = text.trim()
        if (q != found.value.query.orEmpty()) lookup.find(q.ifEmpty { null }, wait = 300)
    }

    fun retry() = lookup.retry()
}

/** How many albums or artists are loaded at a time. */
private const val PAGE = 200
