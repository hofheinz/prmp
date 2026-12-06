package io.github.hofheinz.prmp.api

import io.github.hofheinz.prmp.data.ServerConfig
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.serializer
import okhttp3.HttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.TimeUnit

/** An error answer from the player (`{"error": code, "message": text}`) or a transport failure. */
class ApiException(val status: Int, val code: String, message: String) : IOException(message)

private val JSON_TYPE = "application/json".toMediaType()

/** Builds an OkHttp client that only talks to the certificate with fingerprint [fingerprint]. */
fun pinnedClient(fingerprint: String?, token: String? = null): Pair<OkHttpClient, PinnedTrustManager> {
    val tm = PinnedTrustManager(fingerprint)
    val builder = OkHttpClient.Builder()
        .sslSocketFactory(tm.socketFactory(), tm)
        // The pinned certificate is the identity; host names and IPs are not checked.
        .hostnameVerifier { _, _ -> true }
        .connectTimeout(8, TimeUnit.SECONDS)
        // Starting playback may wait for the TV to wake up (up to ~25 s).
        .readTimeout(40, TimeUnit.SECONDS)
        .pingInterval(30, TimeUnit.SECONDS)
        .retryOnConnectionFailure(true)
    if (token != null) {
        builder.addInterceptor { chain ->
            chain.proceed(chain.request().newBuilder().header("Authorization", "Bearer $token").build())
        }
    }
    return builder.build() to tm
}

fun baseUrl(host: String, port: Int): HttpUrl =
    HttpUrl.Builder().scheme("https").host(host).port(port).addPathSegments("api/v1").build()

/** Talks to one paired player. */
class ApiClient(val server: ServerConfig) {
    val http: OkHttpClient = pinnedClient(server.fingerprint, server.token).first
    val base: HttpUrl = baseUrl(server.host, server.port)

    fun url(path: String, vararg query: Pair<String, Any?>): HttpUrl {
        val b = base.newBuilder().addPathSegments(path.trimStart('/'))
        for ((k, v) in query) if (v != null) b.addQueryParameter(k, v.toString())
        return b.build()
    }

    fun coverUrl(albumId: String, size: Int = 256): String = url("covers/$albumId", "size" to size).toString()

    fun eventsRequest(): Request = Request.Builder().url(url("events")).build()

    private suspend fun call(method: String, url: HttpUrl, body: JsonObject? = null): String =
        withContext(Dispatchers.IO) {
            val rb: RequestBody? = when {
                body != null -> body.toString().toRequestBody(JSON_TYPE)
                method == "GET" || method == "DELETE" -> null
                else -> ByteArray(0).toRequestBody(JSON_TYPE)
            }
            http.newCall(Request.Builder().url(url).method(method, rb).build()).execute().use { it.bodyOrThrow() }
        }

    private suspend inline fun <reified T> get(path: String, vararg query: Pair<String, Any?>): T =
        ApiJson.decodeFromString(serializer<T>(), call("GET", url(path, *query)))

    private suspend inline fun <reified T> send(method: String, path: String, body: JsonObject? = null): T =
        ApiJson.decodeFromString(serializer<T>(), call(method, url(path), body))

    // ---- status and transport ----
    suspend fun status(): PlayerStatus = get("status")
    suspend fun play(itemId: Long? = null, force: Boolean = false): PlayerStatus =
        send("POST", "player/play", buildJsonObject { itemId?.let { put("item_id", it) }; put("force", force) })
    suspend fun pause(): PlayerStatus = send("POST", "player/pause")
    suspend fun toggle(force: Boolean = false): PlayerStatus =
        send("POST", "player/toggle", buildJsonObject { put("force", force) })
    suspend fun stop(): PlayerStatus = send("POST", "player/stop")
    suspend fun next(): PlayerStatus = send("POST", "player/next")
    suspend fun previous(): PlayerStatus = send("POST", "player/previous")
    suspend fun seek(positionMs: Long): PlayerStatus =
        send("POST", "player/seek", buildJsonObject { put("position_ms", positionMs.coerceAtLeast(0)) })

    suspend fun setOptions(shuffle: Boolean? = null, repeat: RepeatMode? = null): PlayerStatus =
        send("PUT", "player/options", buildJsonObject {
            shuffle?.let { put("shuffle", it) }
            repeat?.let { put("repeat", it.name.lowercase()) }
        })

    suspend fun volume(cmd: String) {
        call("POST", url("volume/$cmd"))
    }

    // ---- queue ----
    suspend fun queue(): Queue = get("queue")
    suspend fun queueAdd(
        tracks: List<Long> = emptyList(),
        album: String? = null,
        mode: AddMode = AddMode.END,
        play: Boolean = false,
        force: Boolean = false,
    ): QueueAddResult {
        val text = call("POST", url("queue"), buildJsonObject {
            putJsonArray("tracks") { tracks.forEach { add(kotlinx.serialization.json.JsonPrimitive(it)) } }
            album?.let { put("album", it) }
            put("mode", mode.wire)
            put("play", play)
            put("force", force)
        })
        return ApiJson.decodeFromString(QueueAddResult.serializer(), text)
    }
    suspend fun queueRemove(itemId: Long) { call("DELETE", url("queue/$itemId")) }
    suspend fun queueMove(itemId: Long, toIndex: Int) {
        call("POST", url("queue/move"), buildJsonObject { put("item_id", itemId); put("to_index", toIndex) })
    }
    suspend fun queueClear() { call("DELETE", url("queue")) }

    // ---- library ----
    suspend fun stats(): LibraryStats = get("library/stats")
    suspend fun artists(offset: Int, limit: Int = 200): Page<Artist> =
        get("library/artists", "offset" to offset, "limit" to limit)
    suspend fun albums(offset: Int, limit: Int = 200, sort: AlbumSort = AlbumSort.ARTIST, artist: String? = null): Page<Album> =
        get("library/albums", "offset" to offset, "limit" to limit, "sort" to sort.wire, "artist" to artist)
    suspend fun album(id: String): AlbumDetail = get("library/albums/$id")
    suspend fun search(q: String, limit: Int = 50): SearchResult = get("library/search", "q" to q, "limit" to limit)
    suspend fun rescan() { call("POST", url("library/rescan")) }

    // ---- devices ----
    suspend fun devices(): List<Device> = get<DeviceList>("devices").devices
    suspend fun revoke(id: Long) { call("DELETE", url("devices/$id")) }

    companion object {
        /**
         * Pair with the player whose certificate has [fingerprint]: from the QR
         * code, or (manual entry) from [probeFingerprint] after the user
         * compared it with what `prmpctl pair` shows.
         */
        suspend fun pair(host: String, port: Int, fingerprint: String, code: String, deviceName: String): PairResponse =
            withContext(Dispatchers.IO) {
                val (http, _) = pinnedClient(fingerprint)
                val body = buildJsonObject { put("code", code); put("device_name", deviceName) }
                val req = Request.Builder()
                    .url(baseUrl(host, port).newBuilder().addPathSegment("pair").build())
                    .post(body.toString().toRequestBody(JSON_TYPE))
                    .build()
                val text = http.newCall(req).execute().use { it.bodyOrThrow() }
                ApiJson.decodeFromString(PairResponse.serializer(), text)
            }

        /** Connect without a token just to learn the certificate fingerprint. */
        suspend fun probeFingerprint(host: String, port: Int): String = withContext(Dispatchers.IO) {
            val (http, tm) = pinnedClient(null)
            val req = Request.Builder().url(baseUrl(host, port).newBuilder().addPathSegment("status").build()).build()
            try {
                http.newCall(req).execute().close()
            } catch (e: IOException) {
                if (tm.seen == null) throw e
            }
            tm.seen ?: throw IOException("no certificate received")
        }
    }
}

internal fun Response.bodyOrThrow(): String {
    val text = body.string()
    if (isSuccessful) return text
    val err = runCatching { ApiJson.decodeFromString(ApiErrorBody.serializer(), text) }.getOrNull()
    throw ApiException(code, err?.error ?: "http_$code", err?.message?.takeIf { it.isNotEmpty() } ?: message)
}
