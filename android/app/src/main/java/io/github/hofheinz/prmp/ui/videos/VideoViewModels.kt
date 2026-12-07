package io.github.hofheinz.prmp.ui.videos

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.SavedStateHandle
import androidx.lifecycle.viewModelScope
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.Video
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
            } catch (e: Exception) {
                if (e is kotlinx.coroutines.CancellationException) throw e
                _state.update { it.copy(error = e.message ?: e.toString()) }
            }
        }
    }

    /** Look the film up by its IMDb ID and store what was found on the player. */
    fun lookup() {
        val imdb = _state.value.info?.video?.imdb ?: return
        if (_state.value.looking) return
        _state.update { it.copy(looking = true) }
        viewModelScope.launch {
            try {
                val lang = if (Locale.getDefault().language == "de") "de" else "en"
                val (details, poster) = app.movies.lookup(imdb, lang)
                val api = repo.api!!
                api.putVideoDetails(id, details)
                val hadPoster = _state.value.info?.video?.hasPoster == true
                if (poster != null && !hadPoster) api.putPoster(id, poster.bytes, poster.mime)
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

    fun clearDetails() {
        viewModelScope.launch { if (repo.exec { deleteVideoDetails(id) }) load() }
    }

    fun resetState() {
        viewModelScope.launch { if (repo.exec { resetVideo(id) }) load() }
    }

    fun play(resume: Boolean, title: Long? = null) = repo.startCommand { force -> playVideo(id, resume, title, force) }
}
