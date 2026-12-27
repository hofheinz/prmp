package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch

/**
 * Something a screen shows of the player: its [value] once there is one;
 * until then [error] says why not (null: it is on its way). [gone]: the
 * player has it no longer, e.g. a playlist deleted by another device.
 */
data class Loaded<out T>(val value: T? = null, val error: String? = null, val gone: Boolean = false)

/**
 * Loads what a screen shows, by [fetch], for as long as [scope] lives (a
 * view model's): the newest request wins, what is shown stays when a later
 * one fails, and one that failed is made again once the player answers
 * again. Nothing is loaded before the first [load].
 */
class Loader<T : Any>(
    private val repo: PlayerRepository,
    private val scope: CoroutineScope,
    private val fetch: suspend ApiClient.() -> T,
) {
    private val _state = MutableStateFlow(Loaded<T>())
    val state: StateFlow<Loaded<T>> = _state.asStateFlow()

    /** The number of the newest request, and of the one shown. */
    private var newest = 0
    private var shown = 0

    /** The last request failed (whatever is shown). */
    private var failed = false

    /** Something has asked for it. */
    var used = false
        private set

    init {
        scope.launch {
            repo.connection.collect { if (it == Connection.CONNECTED && failed) load() }
        }
    }

    /** Load it (again) without waiting for it. */
    fun load(): Job = scope.launch { refresh() }

    /** Load it (again); what fails is in [state], not thrown. */
    suspend fun refresh() {
        val api = repo.api ?: return
        used = true
        val n = ++newest
        val answer = try {
            Loaded(api.fetch())
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            Loaded(error = repo.why(e), gone = e is ApiException && e.status == 404)
        }
        if (n < shown) return
        shown = n
        failed = answer.value == null && !answer.gone
        // A failure does not take away what is there.
        _state.value = if (failed) _state.value.copy(error = answer.error) else answer
    }

    /** Show [value], which the player has just answered with; requests under way are out of date. */
    fun show(value: T) {
        shown = ++newest
        failed = false
        _state.value = Loaded(value)
    }

    /** Change what is shown, before the player confirms it. */
    fun change(block: (T) -> T) {
        _state.value.value?.let { _state.value = Loaded(block(it)) }
    }

    /** Forget it, and what is on its way: another player is operated. */
    fun clear() {
        shown = ++newest
        failed = false
        used = false
        _state.value = Loaded()
    }

    /** After a failure: back to "on its way", and load it. */
    fun retry() {
        if (_state.value.value == null) _state.value = Loaded()
        load()
    }
}
