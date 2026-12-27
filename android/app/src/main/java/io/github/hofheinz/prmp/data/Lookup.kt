package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.api.ApiClient
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/**
 * A search as it is shown: the [query] asked last (null: none), its
 * [result] or why there is none ([error]); [busy] until either is there.
 */
data class Found<out Q, out T>(
    val query: Q? = null,
    val result: T? = null,
    val error: String? = null,
    val busy: Boolean = false,
)

/**
 * A search on the player, for as long as [scope] lives. A new query takes
 * the place of the one before, whose answer no longer counts.
 */
class Lookup<Q : Any, T : Any>(
    private val repo: PlayerRepository,
    private val scope: CoroutineScope,
    private val fetch: suspend ApiClient.(Q) -> T,
) {
    private val _state = MutableStateFlow(Found<Q, T>())
    val state: StateFlow<Found<Q, T>> = _state.asStateFlow()
    private var job: Job? = null

    /**
     * Look for [query]; null: nothing any more. With [wait] (ms) the player
     * is asked only if no other query follows meanwhile: for searching while
     * somebody types, where the last results stay until the new ones are there.
     */
    fun find(query: Q?, wait: Long = 0) {
        job?.cancel()
        if (query == null) {
            _state.value = Found()
            return
        }
        _state.value = Found(query, if (wait > 0) _state.value.result else null, busy = true)
        job = scope.launch {
            delay(wait)
            val api = repo.api ?: return@launch
            _state.value = try {
                Found(query, api.fetch(query))
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Found(query, error = repo.why(e))
            }
        }
    }

    /** The same again, after a failure. */
    fun retry() = find(_state.value.query)
}
