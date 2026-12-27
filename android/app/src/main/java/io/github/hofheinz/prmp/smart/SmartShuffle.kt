package io.github.hofheinz.prmp.smart

import android.content.Context
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.AddMode
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.RepeatMode
import io.github.hofheinz.prmp.data.PlayerRepository
import io.github.hofheinz.prmp.data.UiSettings
import io.github.hofheinz.prmp.data.readText
import io.github.hofheinz.prmp.data.writeText
import java.io.File
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext

/** What the overview page shows. */
data class Overview(
    val profile: Profile,
    val liked: Map<Facet, List<Preference>>,
    val disliked: Map<Facet, List<Preference>>,
)

/** What the smart-shuffle screen shows ([SmartShuffle.state]). */
data class SmartState(
    /** A batch is being picked and queued. */
    val busy: Boolean = false,
    /** The last batch, with why each track was picked. */
    val picks: List<Scored> = emptyList(),
    /** The catalogue last loaded (null: not yet). */
    val catalog: Catalog? = null,
    /** Why the last batch failed (null: it did not). */
    val error: String? = null,
    /** Bumped whenever the history changes. */
    val historyVersion: Int = 0,
)

/**
 * Smart shuffle: records plays into the local [history] and fills the
 * queue with tracks drawn by [Scoring]. Everything is computed on this
 * device; the player only provides the catalogue and receives track IDs.
 *
 * One instance per process (`PrmpApp.smartShuffle`), started once with
 * [start]. Recording follows `UiPrefs.recordHistory`; topping up the queue
 * follows `UiPrefs.smartTopUp` (when at most [TOP_UP_WHEN_LEFT] tracks
 * are left, playing, without repeat: [TOP_UP_COUNT] more, once per queue
 * version). Suspend functions switch to IO or Default themselves.
 *
 * With several paired players, the history is one (it is the listener's;
 * plays are matched by the recording's MusicBrainz id, else the file's
 * path in the library, not by the player's track ids, so the same track
 * on two players counts once); the catalogue is cached per player
 * (`catalog-<pairing id>.json`) and dropped when the player is forgotten.
 */
class SmartShuffle(
    context: Context,
    private val repo: PlayerRepository,
    private val settings: UiSettings,
    private val scope: CoroutineScope,
) {
    val history = PlayHistory(context)
    private val files = context.filesDir

    /** The cached catalogue of the player operated now (each its own: track ids are the player's). */
    private fun catalogFile(id: Long) = File(files, "catalog-$id.json")
    private val lock = Mutex()
    private var lastTopUpVersion = -1L

    private val _state = MutableStateFlow(SmartState())
    val state: StateFlow<SmartState> = _state.asStateFlow()

    /** Starts recording plays and topping up the queue; call once. */
    fun start() {
        scope.launch {
            // Another player operated: its own catalogue; the old one's stays cached.
            repo.server.map { it?.id }.distinctUntilChanged().drop(1).collect {
                lock.withLock { _state.value = _state.value.copy(catalog = null, picks = emptyList(), error = null) }
                lastTopUpVersion = -1L
            }
        }
        scope.launch(Dispatchers.IO) {
            // A player forgotten: its catalogue too.
            repo.servers.collect { list ->
                val ids = list.map { "catalog-${it.id}.json" }.toSet()
                files.listFiles { f -> f.name.startsWith("catalog-") && f.name !in ids }?.forEach { it.delete() }
            }
        }
        scope.launch {
            var tracker = PlayTracker()
            var player = repo.server.value?.id
            repo.statusUpdates.collect { snap ->
                // Another player: what the last one played has no end known here.
                repo.server.value?.id.let { if (it != player) tracker = PlayTracker().also { _ -> player = it } }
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

    /** The parameters as the settings say now. */
    fun params(): SmartParams = SmartParams(adventure = settings.state.value.smartAdventure.toDouble())

    /**
     * The catalogue, from the cache if the player says it is current.
     * Throws when not paired or the player cannot be reached (without a
     * cached copy that is still current).
     */
    suspend fun catalog(): Catalog = lock.withLock {
        val api = repo.api ?: error("not paired")
        val catalogFile = catalogFile(repo.server.value?.id ?: 0)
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

    /** The favourites as the repository last loaded them (none if not loaded). */
    private fun favorites(): FavoriteSet {
        val f = repo.favorites.value ?: return FavoriteSet()
        return FavoriteSet(
            tracks = f.tracks.map { it.key }.toSet(),
            albums = f.albums.mapNotNull { it.album?.id }.toSet(),
            artists = f.artists.map { it.title }.toSet(),
        )
    }

    /** The profile of the whole history now. */
    suspend fun profile(): Profile = withContext(Dispatchers.IO) {
        Scoring.profile(history.all(), System.currentTimeMillis(), params())
    }

    /**
     * Picks [n] tracks and adds them to the queue ([AddMode.REPLACE] replaces
     * it); [play] starts the first. Leaves out tracks already in the queue
     * (unless replacing). Returns at once; [state] shows the progress, the
     * picks and an error. Does nothing while a batch is under way.
     */
    fun fill(n: Int, mode: AddMode, play: Boolean) {
        if (_state.value.busy) return
        _state.value = _state.value.copy(busy = true, error = null)
        scope.launch {
            val error = try {
                val c = catalog()
                val p = profile()
                val queue = repo.queue.value
                val inQueue = if (mode == AddMode.REPLACE) emptyList() else queue?.inPlayOrder().orEmpty()
                val exclude = inQueue.mapNotNull { it.track?.id }.toSet()
                val picks = withContext(Dispatchers.Default) {
                    val artistIndex = c.artists.withIndex().associate { (i, a) -> a to i }
                    val recent = inQueue.takeLast(SmartParams().artistGap).mapNotNull { e -> e.track?.artist?.let(artistIndex::get) }
                    Scoring.pick(c, p, favorites(), params(), n, System.currentTimeMillis(), exclude, recent)
                }
                val added = if (picks.isEmpty()) null else repo.ask { queueAdd(picks.map { it.track.id }, mode = mode) }
                if (added != null) _state.value = _state.value.copy(picks = picks)
                if (added != null && play) repo.execStart { force -> play(itemId = added.firstItem, force = force) }
                if (picks.isEmpty()) repo.text(R.string.smart_nothing) else null
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                repo.why(e)
            }
            _state.value = _state.value.copy(busy = false, error = error)
        }
    }

    /** Why smart shuffle would (or would not) pick this track now. */
    suspend fun explain(trackId: Long): Scored? {
        val c = catalog()
        val p = profile()
        return withContext(Dispatchers.Default) {
            val t = c.byId[trackId] ?: return@withContext null
            Scoring.score(t, c, p, favorites(), params(), System.currentTimeMillis(), explain = true)
        }
    }

    /** The likes and dislikes per facet, for the overview page. */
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

    /** Plays recorded. */
    suspend fun count(): Int = withContext(Dispatchers.IO) { history.count() }

    /** The newest [limit] plays, newest first. */
    suspend fun recent(limit: Int = 200): List<Play> = withContext(Dispatchers.IO) { history.all(limit) }

    /** The whole history as JSON or CSV text, for a file the user picks. */
    suspend fun export(json: Boolean): String = withContext(Dispatchers.IO) {
        val plays = history.all()
        if (json) PlayHistory.toJson(plays) else PlayHistory.toCsv(plays)
    }

    /** Delete the whole history (and the last picks' reasons). */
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
