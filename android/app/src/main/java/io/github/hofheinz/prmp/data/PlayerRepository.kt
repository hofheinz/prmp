package io.github.hofheinz.prmp.data

import android.os.SystemClock
import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.ApiException
import io.github.hofheinz.prmp.api.ApiJson
import io.github.hofheinz.prmp.api.FavKind
import io.github.hofheinz.prmp.api.Favorites
import io.github.hofheinz.prmp.R
import io.github.hofheinz.prmp.api.InfoSettings
import io.github.hofheinz.prmp.api.Part
import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.Queue
import io.github.hofheinz.prmp.api.QueueAddResult
import io.github.hofheinz.prmp.api.RemoteKeys
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.awaitClose
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.buffer
import kotlinx.coroutines.flow.callbackFlow
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.mapNotNull
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener

/** Events of the player that may wait to be read (each at most a few kB). */
private const val EVENTS_WAITING = 1024

/** Which of the two is too old for the other ([PlayerRepository.outdated]). */
enum class Outdated { PLAYER, APP }

/** State of the event WebSocket to the player ([PlayerRepository.connection]). */
enum class Connection { DISCONNECTED, CONNECTING, CONNECTED }

/** The parts of the player that are switched on; null: nothing is known of it yet. */
val StatusSnapshot?.parts: Set<Part>? get() = this?.status?.parts

/** Whether [part] of the player is switched on, as far as is known. */
fun StatusSnapshot?.has(part: Part): Boolean = this?.status?.has(part) == true

/**
 * Status plus the time it was received ([receivedAt], `elapsedRealtime`
 * ms), for extrapolating the position: the player sends a status on every
 * change, not as time passes.
 */
data class StatusSnapshot(val status: PlayerStatus, val receivedAt: Long = SystemClock.elapsedRealtime()) {
    /** Position of the music in ms at [now]: counted on while playing, at most the duration. */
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
        /** [s]'s music position moved on by the time since [receivedAt] if it plays (pure, for tests). */
        fun extrapolate(s: PlayerStatus, receivedAt: Long, now: Long): Long {
            val base = s.positionMs
            if (s.state != PlayState.PLAYING) return base
            val pos = base + (now - receivedAt).coerceAtLeast(0)
            return s.durationMs?.let { pos.coerceAtMost(it) } ?: pos
        }
    }
}

/**
 * Things the UI should tell the user about ([PlayerRepository.events]);
 * the main scaffold shows them (a snackbar, a dialog).
 */
sealed interface UiEvent {
    /** A short text, already in the user's language or the player's own. */
    data class Message(val text: String) : UiEvent

    /** The TV shows another input; ask before taking it over, then call [retry]. */
    data class ConfirmTakeOver(val retry: suspend () -> Unit) : UiEvent
}

/**
 * The single source of truth for the player operated now ([server], one of
 * the paired [servers]): connection, status, queue. Holds a WebSocket to
 * it while anyone [acquire]s it.
 *
 * One instance per app process (`PrmpApp.repository`), on the app's
 * [scope] (main thread, `Main.immediate`); its flows may be collected
 * anywhere. State flows ([status], [queue], [favorites], …) hold the last
 * known value, null while unknown; the `…Changed` shared flows are
 * signals without replay (buffered, dropped when nobody listens) that
 * tell screens to load their data again. Each reflects one type of event
 * of the player (see [handle]).
 *
 * Connection: [acquire] and [release] count users (the activity while
 * started, the media service); the socket opens with the first and closes
 * 15 s after the last. A lost socket is reopened after 1 s, doubling up
 * to 30 s; a 401 sets [unauthorized] and stops trying. After a reconnect
 * every `…Changed` signal fires once, as events may have been missed.
 *
 * Commands: [exec] (suspending) and [command] (fire and forget) run an
 * [ApiClient] call and turn failures into [UiEvent.Message]s;
 * [execStart] and [startCommand] also ask before taking the TV over from
 * another input.
 */
class PlayerRepository(private val store: ServerStore, private val scope: CoroutineScope) {
    private val _servers = MutableStateFlow(store.all())
    /** Every paired player, in the order paired (Settings → Player). */
    val servers: StateFlow<List<ServerConfig>> = _servers.asStateFlow()

    private val _server = MutableStateFlow(_servers.value.firstOrNull { it.id == store.active } ?: _servers.value.firstOrNull())
    /** The player operated now, one of [servers]; null while none is paired (the pairing screen shows). */
    val server: StateFlow<ServerConfig?> = _server.asStateFlow()

    /** The client of the player operated now, null while none; replaced by [switchTo]. Read it once per use. */
    @Volatile
    var api: ApiClient? = _server.value?.let(::ApiClient)
        private set

    /** Clients of the other paired players, made when first asked for ([apiFor]). */
    private val others = java.util.concurrent.ConcurrentHashMap<Long, ApiClient>()

    /**
     * A client of paired player [id] whether operated or not (the lights
     * widget keeps to the player it was set up for); null if it is not
     * paired (any more).
     */
    fun apiFor(id: Long): ApiClient? {
        if (id == _server.value?.id) return api
        val s = _servers.value.firstOrNull { it.id == id } ?: return null
        return others.getOrPut(id) { ApiClient(s) }
    }

    private val _tvChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    private val _recordingsChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    private val _lyricsChanged = MutableSharedFlow<Long?>(extraBufferCapacity = 8)

    /** Lyrics of a track changed on the player (null: possibly of any track). */
    val lyricsChanged: SharedFlow<Long?> = _lyricsChanged.asSharedFlow()

    /** Connected before: a reconnect may have missed events. */
    private var everConnected = false

    /** The channel list changed (imported, a channel hidden): event `tv`. */
    val tvChanged: SharedFlow<Unit> = _tvChanged.asSharedFlow()
    private val _tvGuideChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** The guide's address or schedule changed, or an update started or ended: event `tv_guide`. */
    val tvGuideChanged: SharedFlow<Unit> = _tvGuideChanged.asSharedFlow()
    private val _info = MutableStateFlow<InfoSettings?>(null)
    /** The information pages as they are set up; null until loaded, or while they are switched off. */
    val info: StateFlow<InfoSettings?> = _info.asStateFlow()
    private val _keys = MutableStateFlow<RemoteKeys?>(null)
    /** What the keys of remote controls do; null until [refreshKeys]. */
    val keys: StateFlow<RemoteKeys?> = _keys.asStateFlow()
    /** A recording was planned, started, finished or removed: event `recordings`. */
    val recordingsChanged: SharedFlow<Unit> = _recordingsChanged.asSharedFlow()
    private val _devicesChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 1)

    /** A device was paired, removed or given another role: event `devices` (after [refreshRole]). */
    val devicesChanged: SharedFlow<Unit> = _devicesChanged.asSharedFlow()
    private val _status = MutableStateFlow<StatusSnapshot?>(null)
    /**
     * The newest status (`GET /status`, `status` events, command answers),
     * never older than one shown before (by `seq`); null until the first after
     * connecting or pairing. Keeps `server` (name, parts) from the
     * first status of a connection, as later events leave it out.
     */
    val status: StateFlow<StatusSnapshot?> = _status.asStateFlow()

    private val _queue = MutableStateFlow<Queue?>(null)
    /** The music queue, fetched again whenever its version changes; null until loaded. */
    val queue: StateFlow<Queue?> = _queue.asStateFlow()

    private val _connection = MutableStateFlow(Connection.DISCONNECTED)
    /** The event socket's state; [Connection.CONNECTED] means events arrive. */
    val connection: StateFlow<Connection> = _connection.asStateFlow()

    private val _unauthorized = MutableStateFlow(false)
    /** True when the player rejected our token (device revoked); cleared by pairing again. */
    val unauthorized: StateFlow<Boolean> = _unauthorized.asStateFlow()

    private val _outdated = MutableStateFlow<Outdated?>(null)
    /** The player and the app do not speak the same version of the interface; null: they do, or it is not known. */
    val outdated: StateFlow<Outdated?> = _outdated.asStateFlow()

    private val _scanning = MutableStateFlow(false)
    /** The music library is being scanned (status and `music_scan` events). */
    val scanning: StateFlow<Boolean> = _scanning.asStateFlow()

    private val _libraryChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    /** A music library scan ended: lists of albums, artists and tracks are out of date. */
    val libraryChanged: SharedFlow<Unit> = _libraryChanged.asSharedFlow()

    private val _favorites = MutableStateFlow<Favorites?>(null)
    /** The favourites (look one up by [isFavorite]); null until loaded, or without the music library. */
    val favorites: StateFlow<Favorites?> = _favorites.asStateFlow()

    private val _playlistsChanged = MutableSharedFlow<Long?>(extraBufferCapacity = 8)
    /** A playlist was created, changed or deleted by any client: its id, or null for any. */
    val playlistsChanged: SharedFlow<Long?> = _playlistsChanged.asSharedFlow()

    private val _artistImageChanged = MutableSharedFlow<String?>(extraBufferCapacity = 16)
    /** A picture of an artist changed (its name; null: not said). */
    val artistImageChanged: SharedFlow<String?> = _artistImageChanged.asSharedFlow()

    private val _videosChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 8)
    /** The video library or a video's state changed (scan, resume position, details): event `videos`. */
    val videosChanged: SharedFlow<Unit> = _videosChanged.asSharedFlow()

    private val _onlineChanged = MutableSharedFlow<String?>(extraBufferCapacity = 8)
    /** Online favourites, playlists or history changed (the event's `what`; null: possibly all). */
    val onlineChanged: SharedFlow<String?> = _onlineChanged.asSharedFlow()

    private val _webChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 8)
    /** The web bookmarks changed: event `web`. */
    val webChanged: SharedFlow<Unit> = _webChanged.asSharedFlow()

    private val _radioChanged = MutableSharedFlow<String?>(extraBufferCapacity = 8)
    /** Radio favourites or the recent stations changed (`what`: "favorites" or "recent"; null: possibly both). */
    val radioChanged: SharedFlow<String?> = _radioChanged.asSharedFlow()

    private val _sharedLink = MutableStateFlow<String?>(null)
    /** A link shared to the app (from YouTube, a browser), for the Online videos tab; null once taken. */
    val sharedLink: StateFlow<String?> = _sharedLink.asStateFlow()

    /** Hand a shared link to the Online videos tab, or (null) mark it taken. */
    fun shareLink(url: String?) {
        _sharedLink.value = url
    }

    private val _lightsChanged = MutableSharedFlow<Unit>(extraBufferCapacity = 8)
    /** The lights' settings or states changed (by any client, a remote, the music): event `lights`. */
    val lightsChanged: SharedFlow<Unit> = _lightsChanged.asSharedFlow()

    private val _zigbee = MutableSharedFlow<kotlinx.serialization.json.JsonObject>(extraBufferCapacity = 32)
    /** Zigbee network events as they came (`type: zigbee`): devices joining, remote buttons. */
    val zigbee: SharedFlow<kotlinx.serialization.json.JsonObject> = _zigbee.asSharedFlow()

    private val _statusUpdates = MutableSharedFlow<StatusSnapshot>(extraBufferCapacity = 64)
    /** Every status as it arrives (unlike [status], never conflated; up to 64 buffered): for the play history. */
    val statusUpdates: SharedFlow<StatusSnapshot> = _statusUpdates.asSharedFlow()

    private val _events = MutableSharedFlow<UiEvent>(extraBufferCapacity = 8)
    /** Messages and questions for the user; up to 8 buffered, none replayed. */
    val events: SharedFlow<UiEvent> = _events.asSharedFlow()

    private var users = 0
    private var connectJob: Job? = null
    private var stopJob: Job? = null

    // ---- pairing ----

    /**
     * A new pairing: stores [config] (replacing an earlier pairing with the
     * same player) and operates that player from now on.
     */
    suspend fun setServer(config: ServerConfig) {
        val stored = withContext(Dispatchers.IO) { store.add(config) }
        others.remove(stored.id)
        _servers.value = store.all()
        activate(stored)
    }

    /** Operate paired player [id] from now on (Settings → Player); nothing if it is the one operated. */
    fun switchTo(id: Long) {
        if (id == _server.value?.id) return
        activate(_servers.value.firstOrNull { it.id == id } ?: return)
    }

    /**
     * Operate [config] (or none): the old player's state is forgotten and
     * the connection opened again if anyone uses it. Screens start afresh
     * (the activity keys them by [ServerConfig.id]); caches of the app
     * that belong to one player follow [server].
     */
    @androidx.annotation.VisibleForTesting
    internal fun activate(config: ServerConfig?) {
        store.activate(config?.id ?: 0)
        disconnect()
        api = config?.let(::ApiClient)
        everConnected = false
        _server.value = config
        _unauthorized.value = false
        _outdated.value = null
        _status.value = null
        synchronized(this) { lastSeq = 0 }
        _queue.value = null
        fetching = null
        _favorites.value = null
        _info.value = null
        _keys.value = null
        _scanning.value = false
        if (config != null && users > 0) connect()
    }

    /** Give player [id] the name [label] on this device ("": its own name again). */
    fun rename(id: Long, label: String) {
        val s = _servers.value.firstOrNull { it.id == id } ?: return
        update(s.copy(label = label.trim()))
    }

    /** Store [s] (a stored pairing with new fields) and show it. */
    private fun update(s: ServerConfig) {
        store.update(s)
        _servers.value = _servers.value.map { if (it.id == s.id) s else it }
        if (_server.value?.id == s.id) _server.value = s
    }

    /**
     * Forget pairing [id] on this device only (the token stays valid on the
     * player). If it was operated, the first other paired player is
     * operated now, or none (the pairing screen shows).
     */
    fun forget(id: Long) {
        store.remove(id)
        others.remove(id)
        _servers.value = store.all()
        if (_server.value?.id == id) activate(_servers.value.firstOrNull())
    }

    /** Forget the player operated now on this device only (see [forget]). */
    fun unpair() {
        _server.value?.let { forget(it.id) }
    }

    /** Remove this device from player [id] (best effort; default: the one operated), then forget it here. */
    fun removeThisDevice(id: Long? = _server.value?.id) {
        val s = _servers.value.firstOrNull { it.id == id } ?: return
        val a = apiFor(s.id)
        scope.launch {
            if (a != null) runCatching { a.revoke(s.deviceId) }
            forget(s.id)
        }
    }

    // ---- connection lifecycle ----

    /** One more user of the event socket: connects if not connected; cancels a pending close. */
    @Synchronized
    fun acquire() {
        users++
        stopJob?.cancel()
        stopJob = null
        if (connectJob?.isActive != true) connect()
    }

    /** One user fewer: with none left, the socket closes after 15 s. Calls must pair with [acquire]. */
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

    /** (Re)starts the loop that keeps the event socket open, with back-off; see the class. */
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
                            _outdated.value = null
                            backoff = 1_000L
                            refreshQueue()
                            refreshRole()
                            if (everConnected) catchUp()
                            everConnected = true
                        }
                        is WsEvent.Text -> {} // Read by [events] already.
                        is WsEvent.Message -> if (a === api) handle(ev)
                        is WsEvent.Failure -> code = ev.code
                    }
                }
                _connection.value = Connection.DISCONNECTED
                // Tried again all the same: one of the two may be updated meanwhile.
                when (code) {
                    404 -> _outdated.value = Outdated.PLAYER
                    410 -> _outdated.value = Outdated.APP
                }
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
        refreshInfo()
    }

    /** The role may have changed since pairing (by an admin device or `prmpctl devices role`). */
    suspend fun refreshRole() {
        val a = api ?: return
        val me = runCatching { a.me() }.getOrNull() ?: return
        val cur = _server.value ?: return
        if (a === api && me.id == cur.deviceId && me.role != cur.role) update(cur.copy(role = me.role))
    }

    @Synchronized
    private fun disconnect() {
        connectJob?.cancel()
        connectJob = null
        _connection.value = Connection.DISCONNECTED
    }

    private sealed interface WsEvent {
        data object Open : WsEvent
        /** A text as it came, not read yet; [at]: when (`elapsedRealtime` ms). */
        data class Text(val text: String, val at: Long) : WsEvent
        /** A text read: the event's fields, and the [status] of a `status` event. */
        data class Message(val fields: JsonObject, val status: PlayerStatus?, val at: Long) : WsEvent
        data class Failure(val code: Int?) : WsEvent
    }

    /**
     * The event socket as a flow: [WsEvent.Open], a [WsEvent.Message] for
     * each text, and a [WsEvent.Failure] with the HTTP status of a refused
     * upgrade (401: token revoked). Completes when the socket closes;
     * cancelling closes it. Texts are read off the main thread, in order;
     * should [EVENTS_WAITING] of them ever wait, the socket is closed
     * rather than some of them lost: connecting again loads everything.
     */
    private fun events(a: ApiClient): Flow<WsEvent> = callbackFlow<WsEvent> {
        val ws = a.http.newWebSocket(a.eventsRequest(), object : WebSocketListener() {
            override fun onOpen(webSocket: WebSocket, response: Response) {
                trySend(WsEvent.Open)
            }

            override fun onMessage(webSocket: WebSocket, text: String) {
                if (trySend(WsEvent.Text(text, SystemClock.elapsedRealtime())).isFailure) webSocket.cancel()
            }

            override fun onClosing(webSocket: WebSocket, code: Int, reason: String) {
                webSocket.close(1000, null)
                channel.close()
            }

            override fun onClosed(webSocket: WebSocket, code: Int, reason: String) {
                channel.close()
            }

            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) {
                trySend(WsEvent.Failure(response?.code ?: (t as? ApiException)?.status))
                channel.close()
            }
        })
        awaitClose { ws.cancel() }
    }
        .buffer(EVENTS_WAITING)
        .mapNotNull { if (it is WsEvent.Text) read(it) else it }
        .flowOn(Dispatchers.Default)

    /** The event in [e]; null if it does not parse. */
    private fun read(e: WsEvent.Text): WsEvent.Message? = runCatching {
        val o = ApiJson.parseToJsonElement(e.text).jsonObject
        val status = o["type"]?.jsonPrimitive?.content == "status"
        WsEvent.Message(o, if (status) ApiJson.decodeFromJsonElement(PlayerStatus.serializer(), o) else null, e.at)
    }.getOrNull()

    /**
     * One event of the player, by its `type`: `status` is applied; `queue`,
     * `favorites`, `info_pages`, `keys` and `devices` load again what changed; `music_scan`, `playlists`,
     * `videos`, `artist_image`, `lights`, `zigbee`, `tv`, `tv_guide`,
     * `recordings`, `online`, `radio`, `web`, `lyrics` fire their flow;
     * `error`, `notice` and `lights_problem` become messages. Unknown types
     * are ignored (newer players may send more).
     */
    private fun handle(event: WsEvent.Message) {
        val obj = event.fields
        when (obj["type"]?.jsonPrimitive?.content) {
            "status" -> event.status?.let { applyStatus(it, event.at) }
            "queue" -> queueChanged(obj["version"]?.jsonPrimitive?.longOrNull)
            "music_scan" -> {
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
            "info_pages" -> scope.launch { refreshInfo() }
            // Loaded where they are shown.
            "keys" -> if (_keys.value != null) scope.launch { refreshKeys() }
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

    /**
     * Shows [status] unless an older one (lower `seq`) arrives late; fetches
     * the queue if its version changed and the favourites with the first
     * status. Called from the socket and with command answers; [at]: when it
     * arrived.
     */
    private fun applyStatus(status: PlayerStatus, at: Long = SystemClock.elapsedRealtime()) {
        // The answer to a command and a status event can arrive in either
        // order: never go back to an older status (e.g. "playing" after the
        // event "paused" for the same press).
        synchronized(this) {
            val seq = status.seq
            if (seq < lastSeq) return
            lastSeq = seq
        }
        val first = _status.value == null
        // Only the first status of a connection (and GET /status) names the
        // server and its parts; later events leave them out.
        val prev = _status.value?.status
        val s = if (status.server == null && prev?.server != null) status.copy(server = prev.server) else status
        val snap = StatusSnapshot(s, at)
        _status.value = snap
        // The player's own name (its host name, since 0.8.9), kept with the pairing.
        val name = status.server?.name
        val cur = _server.value
        if (name != null && cur != null && name != cur.name && name != "prmp") update(cur.copy(name = name))
        _statusUpdates.tryEmit(snap)
        if (first) scope.launch { refreshFavorites(); refreshInfo() }
        s.musicScan?.let { _scanning.value = it.scanning }
        queueChanged(s.queueVersion)
    }

    /** The version of the queue being fetched, if any. */
    private var fetching: Long? = null

    /**
     * The queue is at [version] now (null: not said): fetch it, unless it
     * is known or on its way (one change arrives as an event and with the
     * status).
     */
    private fun queueChanged(version: Long?) {
        if (version != null && (version == _queue.value?.version || version == fetching)) return
        fetching = version
        scope.launch {
            try {
                refreshQueue()
            } finally {
                if (fetching == version) fetching = null
            }
        }
    }

    /** Load the queue now; failures are ignored (the next event tries again). */
    suspend fun refreshQueue() {
        val a = api ?: return
        runCatching { a.queue() }.onSuccess { if (a === api) _queue.value = it }
    }

    /** Whether [part] is known to be switched off on the player. */
    private fun lacks(part: Part): Boolean = _status.value.parts?.contains(part) == false

    /** Load the information pages' setup again; failures keep what is known. */
    suspend fun refreshInfo() {
        val a = api ?: return
        if (lacks(Part.INFO_PAGES)) return
        runCatching { a.info() }.onSuccess { if (a === api) _info.value = it }
    }

    /** Change the information pages ([exec]); [info] follows at once. */
    suspend fun changeInfo(block: suspend ApiClient.() -> InfoSettings): Boolean {
        val a = api ?: return false
        return exec { block().also { if (a === api) _info.value = it } }
    }

    /** Load what the keys of remote controls do; failures are ignored. */
    suspend fun refreshKeys() {
        val a = api ?: return
        if (lacks(Part.KEYS)) return
        runCatching { a.keys(detailsLanguage()) }.onSuccess { if (a === api) _keys.value = it }
    }

    /** Assign keys to actions, or set their waiting times ([exec]); [keys] follows at once. */
    suspend fun changeKeys(assign: Map<String, String?> = emptyMap(), numberWait: Double? = null, longPress: Double? = null): Boolean {
        val a = api ?: return false
        return exec { setKeys(detailsLanguage(), assign, numberWait, longPress).also { if (a === api) _keys.value = it } }
    }

    /** Load the favourites now, unless the player lacks them; failures are ignored. */
    suspend fun refreshFavorites() {
        val a = api ?: return
        if (lacks(Part.MUSIC)) return
        runCatching { a.favorites() }.onSuccess { if (a === api) _favorites.value = it }
    }

    /** Whether [key] (a favourite key, e.g. [io.github.hofheinz.prmp.api.Track.favoriteKey]) is a favourite of [kind]. */
    fun isFavorite(kind: FavKind, key: String): Boolean = _favorites.value?.keys?.contains("${kind.wire}:$key") == true

    /**
     * Add or remove a favourite; [id] is the library ID (track ID, album ID,
     * artist name), [key] its favourite key (for removing). Says so and
     * reloads the favourites when done; failures become messages.
     */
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

    /** Looks up the repository's few user-visible strings by resource id (set by the app; "" until then). */
    var strings: (Int) -> String = { "" }
    private fun ctxString(id: Int) = strings(id)

    /** Show [text] to the user (as [report]). */
    fun message(text: String) {
        _events.tryEmit(UiEvent.Message(text))
    }

    /**
     * Run a command; report failures as a message and return false. A
     * returned status is applied at once.
     *
     * [block] runs in the caller's coroutine (ApiClient switches to IO
     * itself); false at once when not paired. Cancellation is passed on,
     * not reported. A 401 also sets [unauthorized].
     */
    suspend fun exec(block: suspend ApiClient.() -> Any?): Boolean {
        val a = api ?: return false
        return try {
            // Not after a switch to another player meanwhile.
            (a.block() as? PlayerStatus)?.let { if (a === api) applyStatus(it) }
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
            (a.block(false) as? PlayerStatus)?.let { if (a === api) applyStatus(it) }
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

    /** Show a message to the user (an [UiEvent.Message]; dropped if 8 are waiting). */
    fun report(text: String) {
        _events.tryEmit(UiEvent.Message(text))
    }

    /** Show the player's error message; a 401 also sets [unauthorized]. */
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

    /** [exec] on the repository's scope, not waiting for it: for buttons. */
    fun command(block: suspend ApiClient.() -> Any?) {
        scope.launch { exec(block) }
    }

    /** [execStart] on the repository's scope, not waiting for it. */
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

    /** [ApiClient.volume] as a [command]. */
    fun volume(cmd: String, target: String? = null) = command { volume(cmd, target) }
}
