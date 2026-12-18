package io.github.hofheinz.prmp.data

import android.os.SystemClock
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.Favorites
import io.github.hofheinz.prmp.R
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
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener

enum class Connection { DISCONNECTED, CONNECTING, CONNECTED }

/** Status plus the time it was received, for extrapolating the position. */
data class StatusSnapshot(val status: PlayerStatus, val receivedAt: Long = SystemClock.elapsedRealtime()) {
    fun positionNow(now: Long = SystemClock.elapsedRealtime()): Long = extrapolate(status, receivedAt, now)

    /** Position of the playing video, extrapolated while it plays. */
    fun videoPositionNow(now: Long = SystemClock.elapsedRealtime()): Long {
        val v = status.video ?: return 0
        val base = v.positionMs ?: return 0
        if (v.state != "playing") return base
        val pos = base + (now - receivedAt).coerceAtLeast(0)
        return v.durationMs?.let { pos.coerceAtMost(it) } ?: pos
    }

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

    private val _tvChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    private val _recordingsChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    private val _lyricsChanged = MutableSharedFlow<Long?>(extraBufferCapacity = 8)

    /** Lyrics of a track changed on the player (null: possibly of any track). */
    val lyricsChanged: SharedFlow<Long?> = _lyricsChanged.asSharedFlow()

    /** Connected before: a reconnect may have missed events. */
    private var everConnected = false

    /** The channel list changed (imported, a channel hidden). */
    val tvChanged: SharedFlow<Unit> = _tvChanged.asSharedFlow()
    private val _tvGuideChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** The guide's address or schedule changed, or an update started or ended. */
    val tvGuideChanged: SharedFlow<Unit> = _tvGuideChanged.asSharedFlow()
    val recordingsChanged: SharedFlow<Unit> = _recordingsChanged.asSharedFlow()
    private val _devicesChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** A device was paired, removed or given another role. */
    val devicesChanged: SharedFlow<Unit> = _devicesChanged.asSharedFlow()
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

    /** Favourites as "kind:key" (see [Favorites.keys]). */
    private val _favorites = MutableStateFlow<Favorites?>(null)
    val favorites: StateFlow<Favorites?> = _favorites.asStateFlow()

    /** A playlist was created, changed or deleted (by any client). */
    private val _playlistsChanged = MutableSharedFlow<Long?>(extraBufferCapacity = 8)
    val playlistsChanged: SharedFlow<Long?> = _playlistsChanged.asSharedFlow()

    /** The video library or a video's state changed (scan, resume position, details). */
    private val _artistImageChanged = MutableSharedFlow<String?>(extraBufferCapacity = 16)
    /** A picture of an artist changed (its name; null: not said). */
    val artistImageChanged: SharedFlow<String?> = _artistImageChanged.asSharedFlow()
    private val _videosChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 8)
    val videosChanged: SharedFlow<Unit> = _videosChanged.asSharedFlow()

    /** Online favourites, playlists or history changed (`what`; null: possibly all). */
    private val _onlineChanged = MutableSharedFlow<String?>(extraBufferCapacity = 8)
    val onlineChanged: SharedFlow<String?> = _onlineChanged.asSharedFlow()

    /** The web bookmarks changed. */
    private val _webChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 8)
    val webChanged: SharedFlow<Unit> = _webChanged.asSharedFlow()

    /** Radio favourites or the recent stations changed (`what`: "favorites" or "recent"; null: possibly both). */
    private val _radioChanged = MutableSharedFlow<String?>(extraBufferCapacity = 8)
    val radioChanged: SharedFlow<String?> = _radioChanged.asSharedFlow()

    /** A link shared to the app (from YouTube, a browser), for the Online videos tab. */
    private val _sharedLink = MutableStateFlow<String?>(null)
    val sharedLink: StateFlow<String?> = _sharedLink.asStateFlow()

    fun shareLink(url: String?) {
        _sharedLink.value = url
    }

    /** The lights' settings changed (by any client). */
    private val _lightsChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 8)
    val lightsChanged: SharedFlow<Unit> = _lightsChanged.asSharedFlow()

    /** Zigbee network events: devices joining, remote buttons (`type: zigbee`). */
    private val _zigbee = MutableSharedFlow<kotlinx.serialization.json.JsonObject>(extraBufferCapacity = 32)
    val zigbee: SharedFlow<kotlinx.serialization.json.JsonObject> = _zigbee.asSharedFlow()

    /** Every status as it arrives (unlike [status], never conflated): for the play history. */
    private val _statusUpdates = MutableSharedFlow<StatusSnapshot>(extraBufferCapacity = 64)
    val statusUpdates: SharedFlow<StatusSnapshot> = _statusUpdates.asSharedFlow()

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
        everConnected = false
        _server.value = config
        _unauthorized.value = false
        _status.value = null
        synchronized(this) { lastSeq = 0 }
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
                            // Perhaps a restarted player, counting from 1 again.
                            synchronized(this@PlayerRepository) { lastSeq = 0 }
                            _connection.value = Connection.CONNECTED
                            backoff = 1_000L
                            refreshQueue()
                            refreshRole()
                            if (everConnected) catchUp()
                            everConnected = true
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

    /**
     * After a reconnect (app in the background, network gone): events sent
     * meanwhile were missed, so everything shown is loaded again.
     */
    private suspend fun catchUp() {
        _libraryChanged.tryEmit(Unit)
        _playlistsChanged.tryEmit(null)
        _videosChanged.tryEmit(Unit)
        _lightsChanged.tryEmit(Unit)
        _tvChanged.tryEmit(Unit)
        _tvGuideChanged.tryEmit(Unit)
        _recordingsChanged.tryEmit(Unit)
        _onlineChanged.tryEmit(null)
        _radioChanged.tryEmit(null)
        _webChanged.tryEmit(Unit)
        _lyricsChanged.tryEmit(null)
        _devicesChanged.tryEmit(Unit)
        refreshFavorites()
    }

    /** The role may have changed since pairing (by an admin device or `prmpctl role`). */
    suspend fun refreshRole() {
        val a = api ?: return
        val me = runCatching { a.me() }.getOrNull() ?: return
        val cur = _server.value ?: return
        if (me.id == cur.deviceId && me.role != cur.role) {
            store.updateRole(me.role)
            _server.value = cur.copy(role = me.role)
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
            "favorites" -> scope.launch { refreshFavorites() }
            "playlists" -> _playlistsChanged.tryEmit(obj["playlist"]?.jsonPrimitive?.longOrNull)
            "videos" -> _videosChanged.tryEmit(Unit)
            "artist_image" -> _artistImageChanged.tryEmit(obj["name"]?.jsonPrimitive?.contentOrNull)
            "lights" -> _lightsChanged.tryEmit(Unit)
            "zigbee" -> _zigbee.tryEmit(obj)
            // Only while debug mode is on (Lights → music → diagnostics).
            "lights_problem" -> {
                val target = obj["target"]?.jsonPrimitive?.content ?: return
                val what = obj["what"]?.jsonPrimitive?.content.orEmpty()
                _events.tryEmit(UiEvent.Message(ctxString(R.string.lights_diag_problem).format(target, what)))
            }
            "tv" -> _tvChanged.tryEmit(Unit)
            "tv_guide" -> _tvGuideChanged.tryEmit(Unit)
            "recordings" -> _recordingsChanged.tryEmit(Unit)
            "online" -> _onlineChanged.tryEmit(obj["what"]?.jsonPrimitive?.content)
            "radio" -> _radioChanged.tryEmit(obj["what"]?.jsonPrimitive?.content)
            "web" -> _webChanged.tryEmit(Unit)
            "lyrics" -> _lyricsChanged.tryEmit(obj["track"]?.jsonPrimitive?.longOrNull)
            "devices" -> scope.launch { refreshRole(); _devicesChanged.tryEmit(Unit) }
            "error" -> {
                val msg = obj["message"]?.jsonPrimitive?.content ?: return
                val channel = obj["channel"]?.jsonPrimitive?.content
                if (obj["code"]?.jsonPrimitive?.content == "tv_no_signal" && channel != null) {
                    _events.tryEmit(UiEvent.Message(ctxString(R.string.tv_no_signal).format(channel)))
                } else if (obj["code"]?.jsonPrimitive?.content == "web_ended") {
                    _events.tryEmit(UiEvent.Message(ctxString(R.string.web_ended)))
                } else {
                    _events.tryEmit(UiEvent.Message(msg))
                }
            }
            "notice" -> if (obj["code"]?.jsonPrimitive?.content == "tv_standby") {
                val id = when (obj["action"]?.jsonPrimitive?.content) {
                    "paused" -> R.string.notice_tv_standby_paused
                    "stopped" -> R.string.notice_tv_standby_stopped
                    "rewaking" -> R.string.notice_tv_standby_rewaking
                    "rewake_failed" -> R.string.notice_tv_standby_rewake_failed
                    else -> return
                }
                _events.tryEmit(UiEvent.Message(ctxString(id)))
            } else if (obj["code"]?.jsonPrimitive?.content == "tv_input") {
                val id = when (obj["action"]?.jsonPrimitive?.content) {
                    "paused" -> R.string.notice_tv_input_paused
                    "stopped" -> R.string.notice_tv_input_stopped
                    else -> return
                }
                _events.tryEmit(UiEvent.Message(ctxString(id)))
            }
        }
    }

    /** The newest status shown (`seq`); 0 after (re)connecting. */
    private var lastSeq = 0L

    private fun applyStatus(status: PlayerStatus) {
        // The answer to a command and a status event can arrive in either
        // order: never go back to an older status (e.g. "playing" after the
        // event "paused" for the same press).
        synchronized(this) {
            val seq = status.seq
            if (seq != null && seq < lastSeq) return
            if (seq != null) lastSeq = seq
        }
        val first = _status.value == null
        // Only the first status of a connection (and GET /status) names the
        // server and its capabilities; later events leave them out.
        val prev = _status.value?.status
        val s = if (status.server == null && prev?.server != null) status.copy(server = prev.server) else status
        val snap = StatusSnapshot(s)
        _status.value = snap
        _statusUpdates.tryEmit(snap)
        if (first) scope.launch { refreshFavorites() }
        s.library?.let { _scanning.value = it.scanning }
        if (s.queueVersion != _queue.value?.version) scope.launch { refreshQueue() }
    }

    suspend fun refreshQueue() {
        val a = api ?: return
        runCatching { a.queue() }.onSuccess { _queue.value = it }
    }

    suspend fun refreshFavorites() {
        val a = api ?: return
        if (_status.value?.status?.server?.capabilities?.contains("favorites") == false) return
        runCatching { a.favorites() }.onSuccess { _favorites.value = it }
    }

    fun isFavorite(kind: FavKind, key: String): Boolean = _favorites.value?.keys?.contains("${kind.wire}:$key") == true

    /** Add or remove a favourite; [id] is the library ID (track ID, album ID, artist name). */
    fun setFavorite(kind: FavKind, id: String, key: String, on: Boolean) {
        scope.launch {
            val ok = exec { if (on) setFavorite(kind, id) else removeFavorite(kind, key) }
            if (ok) {
                _events.tryEmit(UiEvent.Message(ctxString(if (on) R.string.msg_favorite_added else R.string.msg_favorite_removed)))
                refreshFavorites()
            }
        }
    }

    // ---- commands ----

    /** Short user-visible strings from the repository (set by the app). */
    var strings: (Int) -> String = { "" }
    private fun ctxString(id: Int) = strings(id)

    fun message(text: String) {
        _events.tryEmit(UiEvent.Message(text))
    }

    /**
     * Run a command; report failures as a message and return false. A
     * returned status is applied at once.
     */
    suspend fun exec(block: suspend ApiClient.() -> Any?): Boolean {
        val a = api ?: return false
        return try {
            (a.block() as? PlayerStatus)?.let(::applyStatus)
            true
        } catch (e: ApiException) {
            report(e)
            false
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            _events.tryEmit(UiEvent.Message(e.message ?: e.toString()))
            false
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
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            _events.tryEmit(UiEvent.Message(e.message ?: e.toString()))
        }
    }

    /** Show a message to the user. */
    fun report(text: String) {
        _events.tryEmit(UiEvent.Message(text))
    }

    fun report(e: ApiException) {
        if (e.status == 401) _unauthorized.value = true
        _events.tryEmit(UiEvent.Message(e.message ?: e.code))
    }

    /** Record a programme on the player; say so when it is planned. */
    fun scheduleRecording(channel: Long, start: Long, stop: Long, title: String, desc: String?) {
        scope.launch {
            if (exec { record(channel, start, stop, title, desc) }) {
                message(ctxString(R.string.rec_planned).format(title))
                _recordingsChanged.tryEmit(Unit)
            }
        }
    }

    /** Cancel a planned recording or end a running one (what it got is kept); say so. */
    fun cancelRecording(id: Long, title: String, running: Boolean) {
        scope.launch {
            if (exec { stopRecording(id) }) {
                message(ctxString(if (running) R.string.rec_stopped else R.string.rec_cancelled).format(title))
                _recordingsChanged.tryEmit(Unit)
            }
        }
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
    fun addAndPlay(offset: Int = 0, add: suspend ApiClient.() -> QueueAddResult) =
        addThenPlay<QueueAddResult> { it.firstItem + offset }(add)

    /** Like [addAndPlay] with a free choice of the item to play (null: none). */
    fun <R> addThenPlay(pick: (R) -> Long?): (suspend ApiClient.() -> R) -> Unit = { add ->
        val a = api
        if (a != null) {
            scope.launch {
                val r = try {
                    a.add()
                } catch (e: ApiException) {
                    report(e)
                    return@launch
                } catch (e: kotlinx.coroutines.CancellationException) {
                    throw e
                } catch (e: Exception) {
                    _events.tryEmit(UiEvent.Message(e.message ?: e.toString()))
                    return@launch
                }
                val item = pick(r) ?: return@launch
                execStart { force -> play(itemId = item, force = force) }
            }
        }
    }

    private val _playBusy = MutableStateFlow(false)

    /** A play/pause command is on its way (the button waits for the player's answer). */
    val playBusy: StateFlow<Boolean> = _playBusy.asStateFlow()

    /**
     * Play or pause, by what the player last reported: an explicit command,
     * so a press crossing a status event changes nothing rather than the
     * opposite. The player answers once the change is done.
     */
    fun togglePlay() {
        val s = _status.value?.status
        val playing = s?.video?.running ?: s?.radio?.running ?: s?.web?.playing ?: (s?.state == PlayState.PLAYING)
        scope.launch {
            _playBusy.value = true
            try {
                if (playing) exec { pause() } else execStart { force -> play(force = force) }
            } finally {
                _playBusy.value = false
            }
        }
    }

    fun volume(cmd: String, target: String? = null) = command { volume(cmd, target) }
}
