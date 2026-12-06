package io.github.hofheinz.prmp.data

import android.os.SystemClock
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.Queue
import io.github.hofheinz.prmp.api.QueueAddResult
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import java.io.IOException

enum class Connection { DISCONNECTED, CONNECTING, CONNECTED }

/** Status plus the time it was received, for extrapolating the position. */
data class StatusSnapshot(val status: PlayerStatus, val receivedAt: Long = SystemClock.elapsedRealtime()) {
    fun positionNow(now: Long = SystemClock.elapsedRealtime()): Long = extrapolate(status, receivedAt, now)

    companion object {
        fun extrapolate(s: PlayerStatus, receivedAt: Long, now: Long): Long {
            val base = s.positionMs
            if (s.state != PlayState.PLAYING) return base
            val pos = base + (now - receivedAt).coerceAtLeast(0)
            return s.durationMs?.let { pos.coerceAtMost(it) } ?: pos
        }
    }
}

/** Things the UI should tell the user about. */
sealed interface UiEvent {
    data class Message(val text: String) : UiEvent

    /** The TV shows another input; ask before taking it over, then call [retry]. */
    data class ConfirmTakeOver(val retry: suspend () -> Unit) : UiEvent
}

/**
 * The single source of truth for the paired player: connection, status,
 * queue. Holds a WebSocket to the player while anyone [acquire]s it.
 */
class PlayerRepository(private val store: ServerStore, private val scope: CoroutineScope) {
    private val _server = MutableStateFlow(store.load())
    val server: StateFlow<ServerConfig?> = _server.asStateFlow()

    @Volatile
    var api: ApiClient? = _server.value?.let(::ApiClient)
        private set

    private val _status = MutableStateFlow<StatusSnapshot?>(null)
    val status: StateFlow<StatusSnapshot?> = _status.asStateFlow()

    private val _queue = MutableStateFlow<Queue?>(null)
    val queue: StateFlow<Queue?> = _queue.asStateFlow()

    private val _connection = MutableStateFlow(Connection.DISCONNECTED)
    val connection: StateFlow<Connection> = _connection.asStateFlow()

    /** True when the player rejected our token (device revoked). */
    private val _unauthorized = MutableStateFlow(false)
    val unauthorized: StateFlow<Boolean> = _unauthorized.asStateFlow()

    private val _scanning = MutableStateFlow(false)
    val scanning: StateFlow<Boolean> = _scanning.asStateFlow()

    private val _libraryChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    val libraryChanged: SharedFlow<Unit> = _libraryChanged.asSharedFlow()

    private val _events = MutableSharedFlow<UiEvent>(extraBufferCapacity = 8)
    val events: SharedFlow<UiEvent> = _events.asSharedFlow()

    private var users = 0
    private var connectJob: Job? = null
    private var stopJob: Job? = null

    // ---- pairing ----

    fun setServer(config: ServerConfig) {
        store.save(config)
        disconnect()
        api = ApiClient(config)
        _server.value = config
        _unauthorized.value = false
        _status.value = null
        _queue.value = null
        if (users > 0) connect()
    }

    fun unpair() {
        disconnect()
        store.clear()
        api = null
        _server.value = null
        _status.value = null
        _queue.value = null
        _unauthorized.value = false
    }

    /** Forget this device on the player too (best effort), then locally. */
    fun removeThisDevice() {
        val a = api
        val id = _server.value?.deviceId
        scope.launch {
            if (a != null && id != null) runCatching { a.revoke(id) }
            unpair()
        }
    }

    // ---- connection lifecycle ----

    @Synchronized
    fun acquire() {
        users++
        stopJob?.cancel()
        stopJob = null
        if (connectJob?.isActive != true) connect()
    }

    @Synchronized
    fun release() {
        users = (users - 1).coerceAtLeast(0)
        if (users == 0) {
            stopJob?.cancel()
            // Keep the socket a little while: rotating the screen or a quick app switch.
            stopJob = scope.launch {
                delay(15_000)
                disconnect()
            }
        }
    }

    /** Reconnect now (e.g. pull-to-refresh or network change). */
    fun reconnect() {
        disconnect()
        if (users > 0) connect()
    }

    @Synchronized
    private fun connect() {
        val a = api ?: return
        connectJob?.cancel()
        connectJob = scope.launch {
            var backoff = 1_000L
            while (true) {
                _connection.value = Connection.CONNECTING
                var code: Int? = null
                events(a).collect { ev ->
                    when (ev) {
                        is WsEvent.Open -> {
                            _connection.value = Connection.CONNECTED
                            backoff = 1_000L
                            refreshQueue()
                        }
                        is WsEvent.Text -> handle(ev.text)
                        is WsEvent.Failure -> code = ev.code
                    }
                }
                _connection.value = Connection.DISCONNECTED
                if (code == 401) {
                    _unauthorized.value = true
                    return@launch
                }
                delay(backoff)
                backoff = (backoff * 2).coerceAtMost(30_000L)
            }
        }
    }

    @Synchronized
    private fun disconnect() {
        connectJob?.cancel()
        connectJob = null
        _connection.value = Connection.DISCONNECTED
    }

    private sealed interface WsEvent {
        data object Open : WsEvent
        data class Text(val text: String) : WsEvent
        data class Failure(val code: Int?) : WsEvent
    }

    private fun events(a: ApiClient) = callbackFlow {
        val ws = a.http.newWebSocket(a.eventsRequest(), object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) {
                trySend(WsEvent.Open)
            }

            override fun onMessage(webSocket: WebSocket, text: String) {
                trySend(WsEvent.Text(text))
            }

            override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                webSocket.close(1000, null)
                channel.close()
            }

            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                channel.close()
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                trySend(WsEvent.Failure(response?.code))
                channel.close()
            }
        })
        awaitClose { ws.cancel() }
    }

    private fun handle(text: String) {
        val obj = runCatching { ApiJson.parseToJsonElement(text) as? JsonObject }.getOrNull() ?: return
        when (obj["type"]?.jsonPrimitive?.content) {
            "status" -> applyStatus(ApiJson.decodeFromJsonElement(PlayerStatus.serializer(), obj))
            "queue" -> {
                val v = obj["version"]?.jsonPrimitive?.longOrNull
                if (v == null || v != _queue.value?.version) scope.launch { refreshQueue() }
            }
            "library" -> {
                val scanning = obj["scanning"]?.jsonPrimitive?.booleanOrNull ?: false
                val was = _scanning.value
                _scanning.value = scanning
                if (was && !scanning) _libraryChanged.tryEmit(Unit)
            }
            "error" -> {
                val msg = obj["message"]?.jsonPrimitive?.content ?: return
                _events.tryEmit(UiEvent.Message(msg))
            }
        }
    }

    private fun applyStatus(s: PlayerStatus) {
        _status.value = StatusSnapshot(s)
        s.library?.let { _scanning.value = it.scanning }
        if (s.queueVersion != _queue.value?.version) scope.launch { refreshQueue() }
    }

    suspend fun refreshQueue() {
        val a = api ?: return
        runCatching { a.queue() }.onSuccess { _queue.value = it }
    }

    // ---- commands ----

    /** Run a command; report failures as a message. A returned status is applied at once. */
    suspend fun exec(block: suspend ApiClient.() -> Any?) {
        val a = api ?: return
        try {
            (a.block() as? PlayerStatus)?.let(::applyStatus)
        } catch (e: ApiException) {
            report(e)
        } catch (e: IOException) {
            _events.tryEmit(UiEvent.Message(e.message ?: e.toString()))
        }
    }

    /**
     * Run a command that starts playback and may have to take the TV over
     * from another input: if the player answers `tv_in_use`, ask the user and
     * retry with `force = true`.
     */
    suspend fun execStart(block: suspend ApiClient.(force: Boolean) -> Any?) {
        val a = api ?: return
        try {
            (a.block(false) as? PlayerStatus)?.let(::applyStatus)
        } catch (e: ApiException) {
            if (e.code == "tv_in_use") {
                _events.tryEmit(UiEvent.ConfirmTakeOver { exec { block(true) } })
            } else {
                report(e)
            }
        } catch (e: IOException) {
            _events.tryEmit(UiEvent.Message(e.message ?: e.toString()))
        }
    }

    private fun report(e: ApiException) {
        if (e.status == 401) _unauthorized.value = true
        _events.tryEmit(UiEvent.Message(e.message ?: e.code))
    }

    fun command(block: suspend ApiClient.() -> Any?) {
        scope.launch { exec(block) }
    }

    fun startCommand(block: suspend ApiClient.(force: Boolean) -> Any?) {
        scope.launch { execStart(block) }
    }

    /**
     * Add to the queue, then play the added item at [offset] (item IDs of one
     * addition are consecutive). Only the play step is retried after asking
     * to take over the TV, so nothing is added twice.
     */
    fun addAndPlay(offset: Int = 0, add: suspend ApiClient.() -> QueueAddResult) {
        val a = api ?: return
        scope.launch {
            val r = try {
                a.add()
            } catch (e: ApiException) {
                report(e)
                return@launch
            } catch (e: IOException) {
                _events.tryEmit(UiEvent.Message(e.message ?: e.toString()))
                return@launch
            }
            execStart { force -> play(itemId = r.firstItem + offset, force = force) }
        }
    }

    fun togglePlay() {
        val playing = _status.value?.status?.state == PlayState.PLAYING
        if (playing) command { pause() } else startCommand { force -> play(force = force) }
    }

    fun volume(cmd: String) = command { volume(cmd) }
}
