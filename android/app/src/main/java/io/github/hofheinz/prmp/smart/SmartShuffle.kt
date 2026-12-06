package io.github.hofheinz.prmp.smart

import android.content.Context
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.RepeatMode
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.UiSettings
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import java.io.File

/** What the overview page shows. */
data class Overview(
    val profile: Profile,
    val liked: Map<Facet, List<Preference>>,
    val disliked: Map<Facet, List<Preference>>,
)

data class SmartState(
    val busy: Boolean = false,
    /** The last batch, with why each track was picked. */
    val picks: List<Scored> = emptyList(),
    val catalog: Catalog? = null,
    val error: String? = null,
    /** Bumped whenever the history changes. */
    val historyVersion: Int = 0,
)

/**
 * Smart shuffle: records plays into the local [history] and fills the
 * queue with tracks drawn by [Scoring]. Everything is computed on this
 * device; the player only provides the catalogue and receives track IDs.
 */
class SmartShuffle(
    context: Context,
    private val repo: PlayerRepository,
    private val settings: UiSettings,
    private val scope: CoroutineScope,
) {
    val history = PlayHistory(context)
    private val tracker = PlayTracker()
    private val catalogFile = File(context.filesDir, "catalog.json")
    private val lock = Mutex()
    private var lastTopUpVersion = -1L

    private val _state = MutableStateFlow(SmartState())
    val state: StateFlow<SmartState> = _state.asStateFlow()

    fun start() {
        scope.launch {
            repo.statusUpdates.collect { snap ->
                val play = tracker.onStatus(snap.status, snap.receivedAt, System.currentTimeMillis()) ?: return@collect
                if (!settings.state.value.recordHistory) return@collect
                withContext(Dispatchers.IO) { history.add(play) }
                bumpHistory()
            }
        }
        scope.launch {
            combine(repo.status, repo.queue) { s, q -> s to q }.collect { (snap, q) ->
                val s = snap?.status ?: return@collect
                if (!settings.state.value.smartTopUp || q == null) return@collect
                if (s.state != PlayState.PLAYING || s.repeat != RepeatMode.OFF) return@collect
                if (q.version == lastTopUpVersion || _state.value.busy) return@collect
                val order = q.inPlayOrder()
                val i = order.indexOfFirst { it.id == s.current?.itemId }
                if (i < 0 || order.size - i - 1 > TOP_UP_WHEN_LEFT) return@collect
                lastTopUpVersion = q.version
                fill(TOP_UP_COUNT, AddMode.END, play = false)
            }
        }
    }

    private fun bumpHistory() {
        _state.value = _state.value.copy(historyVersion = _state.value.historyVersion + 1)
    }

    fun params(): SmartParams = SmartParams(adventure = settings.state.value.smartAdventure.toDouble())

    /** The catalogue, from the cache if the player says it is current. */
    suspend fun catalog(): Catalog = lock.withLock {
        val api = repo.api ?: error("not paired")
        withContext(Dispatchers.IO) {
            val cached = _state.value.catalog ?: runCatching { Catalog.parse(catalogFile.readText()) }.getOrNull()
            val text = api.catalog(cached?.version)
            val fresh = Catalog.parse(text)
            val c = fresh ?: cached ?: Catalog.parse(api.catalog())!!
            if (fresh != null) runCatching { catalogFile.writeText(text) }
            _state.value = _state.value.copy(catalog = c)
            c
        }
    }

    private fun favorites(): FavoriteSet {
        val f = repo.favorites.value ?: return FavoriteSet()
        return FavoriteSet(
            tracks = f.tracks.map { it.key }.toSet(),
            albums = f.albums.mapNotNull { it.album?.id }.toSet(),
            artists = f.artists.map { it.title }.toSet(),
        )
    }

    suspend fun profile(): Profile = withContext(Dispatchers.IO) {
        Scoring.profile(history.all(), System.currentTimeMillis(), params())
    }

    /** Picks [n] tracks and adds them to the queue ([AddMode.REPLACE] replaces it). */
    fun fill(n: Int, mode: AddMode, play: Boolean) {
        if (_state.value.busy) return
        _state.value = _state.value.copy(busy = true, error = null)
        scope.launch {
            try {
                val c = catalog()
                val p = profile()
                val queue = repo.queue.value
                val inQueue = if (mode == AddMode.REPLACE) emptyList() else queue?.inPlayOrder().orEmpty()
                val exclude = inQueue.mapNotNull { it.track?.id }.toSet()
                val artistIndex = c.artists.withIndex().associate { (i, a) -> a to i }
                val recent = inQueue.takeLast(SmartParams().artistGap).mapNotNull { e -> e.track?.artist?.let(artistIndex::get) }
                val picks = withContext(Dispatchers.Default) {
                    Scoring.pick(c, p, favorites(), params(), n, System.currentTimeMillis(), exclude, recent)
                }
                if (picks.isEmpty()) {
                    _state.value = _state.value.copy(busy = false)
                    return@launch
                }
                val ids = picks.map { it.track.id }
                if (play) repo.addAndPlay { queueAdd(ids, mode = mode) } else repo.exec { queueAdd(ids, mode = mode) }
                _state.value = _state.value.copy(busy = false, picks = picks)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.value = _state.value.copy(busy = false, error = e.message ?: e.toString())
            }
        }
    }

    /** Why smart shuffle would (or would not) pick this track now. */
    suspend fun explain(trackId: Long): Scored? {
        val c = catalog()
        val t = c.byId[trackId] ?: return null
        val p = profile()
        return Scoring.score(t, c, p, favorites(), params(), System.currentTimeMillis(), explain = true)
    }

    suspend fun overview(): Overview {
        val p = profile()
        return withContext(Dispatchers.Default) {
            Overview(
                p,
                Facet.entries.associateWith { Scoring.preferences(p, it, limit = 8) },
                Facet.entries.associateWith { Scoring.preferences(p, it, limit = 5, disliked = true) },
            )
        }
    }

    suspend fun count(): Int = withContext(Dispatchers.IO) { history.count() }

    suspend fun recent(limit: Int = 200): List<Play> = withContext(Dispatchers.IO) { history.all(limit) }

    suspend fun export(json: Boolean): String = withContext(Dispatchers.IO) {
        val plays = history.all()
        if (json) PlayHistory.toJson(plays) else PlayHistory.toCsv(plays)
    }

    suspend fun clearHistory() {
        withContext(Dispatchers.IO) { history.clear() }
        _state.value = _state.value.copy(picks = emptyList())
        bumpHistory()
    }

    companion object {
        const val TOP_UP_WHEN_LEFT = 2
        const val TOP_UP_COUNT = 10
    }
}
