package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock

/**
 * An entry of a list with a [key] of its own: its place changes when
 * entries are moved or removed, the key does not, so the screen can tell
 * the rows apart while they move.
 */
data class Row<out E>(val key: Long, val entry: E)

/**
 * [entries] as rows, with the keys of the same entries in [old] (by
 * [identity]; repeated ones in order) and keys from [newKey] for the rest.
 */
internal fun <E> keyRows(entries: List<E>, old: List<Row<E>>, identity: (E) -> String, newKey: () -> Long): List<Row<E>> {
    val free = HashMap<String, ArrayDeque<Long>>()
    old.forEach { free.getOrPut(identity(it.entry)) { ArrayDeque() }.addLast(it.key) }
    return entries.map { Row(free[identity(it)]?.removeFirstOrNull() ?: newKey(), it) }
}

/**
 * A playlist as it is shown: what the player says about it ([info], null:
 * not loaded) and its entries in order; [gone] once it is deleted.
 */
data class ListState<out P, out E>(
    val info: P? = null,
    val rows: List<Row<E>> = emptyList(),
    val error: String? = null,
    val gone: Boolean = false,
)

/**
 * A list on the player that is changed entry by entry and has a version
 * (music playlists, online playlists), for as long as [scope] lives.
 *
 * Moves and removals are shown at once and sent one after the other, each
 * with the version the one before returned: quick edits in a row neither
 * wait for the list to load nor run into a version conflict. Requests that
 * started before an edit are dropped; once the last edit is done (or one
 * fails) the list is loaded again.
 *
 * [fetch] gets the list and its entries, [version] reads its version and
 * [identity] what tells two entries apart.
 */
class EditableList<P : Any, E>(
    private val repo: PlayerRepository,
    private val scope: CoroutineScope,
    private val version: (P) -> Long,
    private val identity: (E) -> String,
    private val fetch: suspend ApiClient.() -> Pair<P, List<E>>,
) {
    private val _state = MutableStateFlow(ListState<P, E>())
    val state: StateFlow<ListState<P, E>> = _state.asStateFlow()

    private val edits = Mutex()
    private var pending = 0
    private var generation = 0
    private var failed = 0
    private var nextKey = 0L

    init {
        scope.launch {
            repo.connection.collect { if (it == Connection.CONNECTED && _state.value.error != null) load() }
        }
    }

    fun load() {
        val gen = generation
        scope.launch {
            val api = repo.api ?: return@launch
            try {
                val (info, entries) = api.fetch()
                if (gen != generation || pending > 0) return@launch
                _state.value = ListState(info, keyRows(entries, _state.value.rows, identity) { nextKey++ })
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                _state.value = if (e is ApiException && e.status == 404) ListState(gone = true) else _state.value.copy(error = repo.why(e))
            }
        }
    }

    /** After a failure: back to "on its way", and load it. */
    fun retry() {
        _state.update { it.copy(error = null) }
        load()
    }

    /**
     * Shows [local] at once (if given), then sends [send] with the version
     * the edits before it left; on a conflict or an error, edits still
     * waiting are dropped and the list is loaded again. What [send] returns
     * of the list (null: nothing) has its new version.
     */
    fun edit(local: ((List<Row<E>>) -> List<Row<E>>)? = null, send: suspend ApiClient.(Long?) -> P?) {
        generation++
        pending++
        if (local != null) _state.update { it.copy(rows = local(it.rows)) }
        val epoch = failed
        scope.launch {
            try {
                edits.withLock {
                    if (epoch != failed) return@withLock
                    var info: P? = null
                    val v = _state.value.info?.let(version)
                    if (repo.exec { info = send(v) }) {
                        info?.let { i -> _state.update { it.copy(info = i) } }
                    } else {
                        failed++
                    }
                }
            } finally {
                pending--
                if (pending == 0) {
                    generation++
                    load()
                }
            }
        }
    }

    /** Takes out the entry with [key]; [send] gets its place and the version. */
    fun remove(key: Long, send: suspend ApiClient.(index: Int, version: Long?) -> P?) {
        val at = _state.value.rows.indexOfFirst { it.key == key }
        if (at < 0) return
        edit({ rows -> rows.filterNot { it.key == key } }) { v -> send(at, v) }
    }

    /** Moves the entry with [key] to place [to] (counted as the player does: after taking it out). */
    fun move(key: Long, to: Int, send: suspend ApiClient.(from: Int, to: Int, version: Long?) -> P?) {
        val rows = _state.value.rows
        val from = rows.indexOfFirst { it.key == key }
        val at = to.coerceIn(0, (rows.size - 1).coerceAtLeast(0))
        if (from < 0 || from == at) return
        edit({ r -> r.toMutableList().apply { add(at, removeAt(from)) } }) { v -> send(from, at, v) }
    }
}
