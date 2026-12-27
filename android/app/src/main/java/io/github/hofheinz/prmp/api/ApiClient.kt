package io.github.hofheinz.prmp.api

import io.github.hofheinz.prmp.data.ServerConfig
import io.github.hofheinz.prmp.data.Token
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.asExecutor
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonObjectBuilder
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonArray
import kotlinx.serialization.serializer
import okhttp3.Call
import okhttp3.HttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody
import okhttp3.RequestBody.Companion.toRequestBody
import okhttp3.Response
import java.io.IOException
import java.util.concurrent.TimeUnit

/**
 * An error answer from the player (HTTP status 400 or more, body
 * `{"error": code, "message": text}`): [status] is the HTTP status, [code]
 * the player's error code (`http_<status>` when the body has none), the
 * message its text (else the HTTP reason). Transport failures (no route,
 * timeout, TLS or certificate pin) are plain [IOException]s, not this.
 */
class ApiException(val status: Int, val code: String, message: String) : IOException(message)

private val JSON_TYPE = "application/json".toMediaType()
private val M3U_TYPE = "audio/x-mpegurl; charset=utf-8".toMediaType()

/**
 * Builds an OkHttp client that only talks to the certificate with SHA-256
 * [fingerprint] (lower-case hex; null: any certificate, only to read its
 * fingerprint, see [PinnedTrustManager]) and sends [token] as
 * `Authorization: Bearer` on every request. Host names are not checked:
 * the pin is the identity. Returns the client and its trust manager, whose
 * `seen` holds the fingerprint met on the last handshake.
 */
fun pinnedClient(fingerprint: String?, token: Token? = null): Pair<OkHttpClient, PinnedTrustManager> {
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
            // Decrypted with the first request, on this thread (see [Token]).
            val text = try {
                token.text
            } catch (e: Exception) {
                throw ApiException(401, "unauthorized", "the stored token cannot be read: $e")
            }
            chain.proceed(chain.request().newBuilder().header("Authorization", "Bearer $text").build())
        }
    }
    return builder.build() to tm
}

/** `https://[host]:[port]/api/v1`; an IPv6 [host] without brackets. */
fun baseUrl(host: String, port: Int): HttpUrl =
    HttpUrl.Builder().scheme("https").host(host).port(port).addPathSegments("api/v1").build()

/**
 * The HTTP API of one paired player ([server]): one function per call,
 * named after what it does, with the endpoint under `/api/v1` in its
 * comment. [io.github.hofheinz.prmp.data.PlayerRepository] holds the one
 * of the current pairing (a new pairing makes a new client).
 *
 * Contract of every `suspend` function: the request and reading its answer
 * run on [Dispatchers.IO], so it may be called from the main thread, and it
 * returns at once when its coroutine is cancelled (see [call]).
 * It throws [ApiException] for an error answer (401 `unauthorized`: the
 * token was revoked; 403 `forbidden`: the call needs the admin role; 404
 * for an unknown id, or a part not enabled on the player (`no_videos`,
 * `radio_off`, `web_off`, …); 409 `tv_in_use`: the TV shows another input,
 * ask and call again with `force = true`; 412 `version_conflict`: the
 * `If-Match` version is out of date), an
 * [IOException] when there is no answer, and a `SerializationException`
 * when the answer does not parse. Functions that return [PlayerStatus]
 * answer the status after the change. Most callers go through
 * `PlayerRepository.exec`, which turns these exceptions into messages.
 *
 * Timeouts: 8 s to connect, 40 s to read (starting playback may wait for
 * the TV to wake up), 150 s for calls that make the player download from
 * the web. Functions ending in `Url` only build addresses, to be fetched
 * with [http] (as the image loader does). Times are Unix seconds and
 * lengths milliseconds unless a name says otherwise.
 */
class ApiClient(val server: ServerConfig) {
    /** Pinned, with the token: for the calls here and for the player's pictures. Made (TLS, the token) when first used. */
    val http: OkHttpClient by lazy { pinnedClient(server.fingerprint, server.token).first }
    /** `https://host:port/api/v1` of [server]. */
    val base: HttpUrl = baseUrl(server.host, server.port)

    /** The address of [path] under [base], with the [query] parameters that are not null (as `toString()`). */
    fun url(path: String, vararg query: Pair<String, Any?>): HttpUrl {
        val b = base.newBuilder().addPathSegments(path.trimStart('/'))
        for ((k, v) in query) if (v != null) b.addQueryParameter(k, v.toString())
        return b.build()
    }

    /** `GET /covers/{albumId}`: the album's cover; [size] in pixels, one of 128, 256, 512 or 1024 (others: 400). */
    fun coverUrl(albumId: String, size: Int = 256): String = url("covers/$albumId", "size" to size).toString()

    /**
     * The request for the live events (`GET /events`, a WebSocket): JSON texts
     * with a `type` (status, queue, library, …), read by `PlayerRepository`.
     */
    fun eventsRequest(): Request = Request.Builder().url(url("events")).build()

    /**
     * Opens the touchpad's stream to the page on the TV (`GET /web/pad`, a
     * WebSocket; capability `web`, since 0.8.3). Each text sent is one
     * input, the JSON of a [webInput] body: `{"move":[dx,dy]}` (page
     * widths, at most ±2), `{"scroll":[dx,dy]}` (page pixels),
     * `{"click":true}`, `{"button":true|false}` (press, release), or a key,
     * text or zoom; at most 16 KiB. The player applies them in order, moves
     * and scrolling that piled up merged into one, and never answers those.
     * [listener] gets back `{"field": "text"|"password"|null}` after a
     * click, a release, a key or text (the kind of field the focus is in);
     * `{"zoom": percent}` after a zoom; `{"error": message}` for a bad or
     * refused input. Does not suspend: OkHttp connects in the background and
     * calls [listener] on its own threads; 404 `web_off` arrives as
     * `onFailure`. The socket sends each small message at once (no Nagle's
     * algorithm). The caller closes it.
     */
    fun webPad(listener: okhttp3.WebSocketListener): okhttp3.WebSocket =
        padHttp.newWebSocket(Request.Builder().url(url("web/pad")).build(), listener)

    private val padHttp: OkHttpClient by lazy { http.newBuilder().socketFactory(NoDelaySockets).build() }

    /**
     * One request: [body] as JSON or [raw] as it is (a POST or PUT with
     * neither sends an empty JSON body), [version] as `If-Match`, [slow] with
     * the long read timeout. Answers the body's text; throws as the class says.
     * Cancelled, it returns at once: a GET is given up, anything else goes on
     * by itself, as the player drops what it does for a request whose
     * connection closes, perhaps half-way.
     */
    private suspend fun call(
        method: String,
        url: HttpUrl,
        body: JsonObject? = null,
        version: Long? = null,
        raw: RequestBody? = null,
        slow: Boolean = false,
    ): String =
        withContext(Dispatchers.IO) {
            val rb: RequestBody? = when {
                raw != null -> raw
                body != null -> body.toString().toRequestBody(JSON_TYPE)
                method == "GET" || method == "DELETE" -> null
                else -> ByteArray(0).toRequestBody(JSON_TYPE)
            }
            val req = Request.Builder().url(url).method(method, rb)
            if (version != null) req.header("If-Match", "\"$version\"")
            (if (slow) slowHttp else http).newCall(req.build()).text(giveUp = method == "GET")
        }

    /** For requests that make the player download (several sites, one after the other). */
    private val slowHttp: OkHttpClient by lazy { http.newBuilder().readTimeout(150, TimeUnit.SECONDS).build() }

    /** `GET` [path] and decode the answer as [T]. */
    private suspend inline fun <reified T> get(path: String, vararg query: Pair<String, Any?>): T =
        decode { call("GET", url(path, *query)) }

    /**
     * What [ask] answers (a [call]), decoded as [T]. Both off the caller's
     * thread, mostly the main one: the library, the queue or the TV guide
     * take a while to read.
     */
    private suspend inline fun <reified T> decode(crossinline ask: suspend () -> String): T =
        withContext(Dispatchers.IO) { ApiJson.decodeFromString(serializer<T>(), ask()) }

    /** [method] on [path] with [body] (and `If-Match` [version]); decode the answer as [T]. */
    private suspend inline fun <reified T> send(method: String, path: String, body: JsonObject? = null, version: Long? = null): T =
        decode { call(method, url(path), body, version) }

    // ---- status and transport ----
    /** `GET /status`: the whole status, with the server's name, version and capabilities. */
    suspend fun status(): PlayerStatus = get("status")
    /**
     * `POST /player/play`: resume what is paused (music, a video, the radio, a
     * page's video), or play queue item [itemId]. [force]: take the TV over
     * from another input (see `tv_in_use` above).
     */
    suspend fun play(itemId: Long? = null, force: Boolean = false): PlayerStatus =
        send("POST", "player/play", buildJsonObject { itemId?.let { put("item_id", it) }; put("force", force) })
    /** `POST /player/pause`: pause what plays. */
    suspend fun pause(): PlayerStatus = send("POST", "player/pause")
    /** `POST /player/toggle`: play or pause by the player's own state ([force] as for [play]). */
    suspend fun toggle(force: Boolean = false): PlayerStatus =
        send("POST", "player/toggle", buildJsonObject { put("force", force) })
    /** `POST /player/stop`: stop the music, end a video or the radio, close a page. */
    suspend fun stop(): PlayerStatus = send("POST", "player/stop")
    /**
     * `POST /player/next`: the next of what plays: queue item, channel, online
     * video of a list, favourite station, or a video's chapter.
     */
    suspend fun next(): PlayerStatus = send("POST", "player/next")
    /** `POST /player/previous`: as [next], backwards (a track well under way starts again). */
    suspend fun previous(): PlayerStatus = send("POST", "player/previous")
    /** `POST /player/seek` to [positionMs] in what plays (negative: 0). */
    suspend fun seek(positionMs: Long): PlayerStatus =
        send("POST", "player/seek", buildJsonObject { put("position_ms", positionMs.coerceAtLeast(0)) })

    /**
     * `PUT /player/options`: every argument that is not null changes that
     * option (values as [PlayerStatus] reports them); null leaves it.
     * [upmixParams] makes the upmix "custom". Each option needs the capability
     * named at its field in [PlayerStatus]; an unknown value is a 400.
     */
    suspend fun setOptions(
        shuffle: Boolean? = null,
        repeat: RepeatMode? = null,
        replaygain: String? = null,
        layout: String? = null,
        upmix: String? = null,
        tvStandby: String? = null,
        tvOn: String? = null,
        tvOnIdle: String? = null,
        upmixParams: Map<String, Float>? = null,
        subtitles: String? = null,
        videoMode: String? = null,
        blackBars: String? = null,
        onlineAutoplay: Boolean? = null,
        volumeOnTv: Boolean? = null,
    ): PlayerStatus =
        send("PUT", "player/options", buildJsonObject {
            upmixParams?.let { m -> put("upmix_params", buildJsonObject { m.forEach { (k, v) -> put(k, v) } }) }
            shuffle?.let { put("shuffle", it) }
            repeat?.let { put("repeat", it.name.lowercase()) }
            replaygain?.let { put("replaygain", it) }
            layout?.let { put("layout", it) }
            upmix?.let { put("upmix", it) }
            tvStandby?.let { put("tv_standby", it) }
            tvOn?.let { put("tv_on", it) }
            tvOnIdle?.let { put("tv_on_idle", it) }
            subtitles?.let { put("subtitles", it) }
            videoMode?.let { put("video_mode", it) }
            blackBars?.let { put("black_bars", it) }
            onlineAutoplay?.let { put("online_autoplay", it) }
            volumeOnTv?.let { put("volume_on_tv", it) }
        })

    /** `GET /video/modes`: the TV's display modes and the setting (capability `video_mode`). */
    suspend fun videoModes(): VideoModes = get("video/modes")

    /** `GET /player/upmix`: presets, adjustable fields with their ranges, the current values. */
    suspend fun upmixInfo(): UpmixInfo = get("player/upmix")

    /** `POST /player/speaker-test`: pink noise on one speaker (fl, fr, c, lfe, sl, sr) or each in turn (all). */
    suspend fun speakerTest(channel: String, force: Boolean = false): PlayerStatus =
        send("POST", "player/speaker-test", buildJsonObject { put("channel", channel); put("force", force) })

    /**
     * `POST /volume/{cmd}`: [cmd] is up, down, mute, unmute or a level
     * 0…100 (software volume only). [target]: "player" (its own volume),
     * "tv" (by CEC), or null: the volume control the player is set up with.
     */
    suspend fun volume(cmd: String, target: String? = null) {
        call("POST", if (target == null) url("volume/$cmd") else url("volume/$cmd", "target" to target))
    }

    /** `POST /tv-power/{on|off}`: the TV on, showing the player, or to standby, by HDMI-CEC (capability `tv_power`). */
    suspend fun tvPower(on: Boolean): PlayerStatus = send("POST", if (on) "tv-power/on" else "tv-power/off")

    // ---- videos ----
    /** `GET /videos`: the video library; [sort] title, added or year (newest first). */
    suspend fun videos(sort: String = "title"): VideoList = get("videos", "sort" to sort)
    /** `GET /videos/{id}`: one video with its stored details. */
    suspend fun video(id: Long): VideoInfo = get("videos/$id")
    /** `GET /videos/{id}/poster`: [size] as for [coverUrl]. */
    fun posterUrl(id: Long, size: Int = 256): String = url("videos/$id/poster", "size" to size).toString()

    /** `POST /videos/{id}/play`: from where it was left ([resume]) or from the start; [title] picks a disc title. */
    suspend fun playVideo(id: Long, resume: Boolean = true, title: Long? = null, force: Boolean = false): PlayerStatus =
        send("POST", "videos/$id/play", buildJsonObject {
            put("resume", resume)
            title?.let { put("title", it) }
            put("force", force)
        })

    /** `DELETE /videos/{id}/state`: forget where playback stopped and what was watched (of one disc [title], or all). */
    suspend fun resetVideo(id: Long, title: Long? = null) {
        call("DELETE", if (title == null) url("videos/$id/state") else url("videos/$id/state", "title" to title))
    }

    /** `GET /videos/{id}/titles`: the titles of a disc; for a Blu-ray the player may need a few seconds. */
    suspend fun videoTitles(id: Long): DiscTitles = get("videos/$id/titles")

    /** `PUT /videos/{id}/episodes`: number of the first episode on a disc of a series; null: count again. */
    suspend fun setFirstEpisode(id: Long, first: Int?): DiscTitles =
        send("PUT", "videos/$id/episodes", buildJsonObject { put("first", first?.let(::JsonPrimitive) ?: JsonNull) })

    /**
     * `PUT /videos/{id}/titles/{title}/episode`: episode number of one title
     * of a series disc; 0: not an episode; null: counted. [season]: another
     * season than the disc's; [count]: episodes the title holds (from 2 sent).
     */
    suspend fun setTitleEpisode(id: Long, title: Long, episode: Int?, season: Int? = null, count: Int = 1): DiscTitles =
        send("PUT", "videos/$id/titles/$title/episode", buildJsonObject {
            put("episode", episode?.let(::JsonPrimitive) ?: JsonNull)
            if (season != null) put("season", season)
            if (count > 1) put("count", count)
        })

    /** `PUT /videos/{id}/titles/{title}/name`; null or blank: the name from the episode guide (capability `title_names`). */
    suspend fun setTitleName(id: Long, title: Long, name: String?): DiscTitles =
        send("PUT", "videos/$id/titles/$title/name", buildJsonObject { put("name", name?.let(::JsonPrimitive) ?: JsonNull) })

    /** `POST /videos/export_metadata`: write the metadata files (.prmp.toml) of all videos into the player's metadata folder. */
    suspend fun exportVideoMetadata(): MetadataExport = send("POST", "videos/export_metadata", buildJsonObject { })

    /** `PUT /videos/{id}/main_title`: the title a film disc plays by default; null: guessed again. */
    suspend fun setMainTitle(id: Long, title: Long?): DiscTitles =
        send("PUT", "videos/$id/main_title", buildJsonObject { put("title", title?.let(::JsonPrimitive) ?: JsonNull) })

    /** `GET /videos/lookup/search`: films and series in Wikidata by title, texts in [lang]; the player makes the request. */
    suspend fun searchVideoDetails(query: String, lang: String): List<VideoHit> =
        get<VideoHits>("videos/lookup/search", "q" to query, "lang" to lang).hits

    /**
     * `POST /videos/{id}/lookup` (slow): have the player look the video up
     * (by [imdb], else its own IMDb ID) and store details, poster and a
     * series' episodes, texts in [lang]. 404 `not_in_wikidata`, 503
     * `downloads_off`, 502 `download_failed`.
     */
    suspend fun lookupVideo(id: Long, imdb: String?, lang: String): VideoLookup =
        decode { call("POST", url("videos/$id/lookup"), buildJsonObject { imdb?.let { put("imdb", it) }; put("lang", lang) }, slow = true) }

    /** `POST /videos/lookup_missing`: start the player's job that fetches all missing details (or join a running one). */
    suspend fun lookupMissing(lang: String): VideoFill = send("POST", "videos/lookup_missing", buildJsonObject { put("lang", lang) })
    /** `GET /videos/lookup_missing`: how the job is doing (also sent as `video_lookup` events). */
    suspend fun lookupMissingState(): VideoFill = get("videos/lookup_missing")
    /** `DELETE /videos/lookup_missing`: stop the job. */
    suspend fun cancelLookupMissing(): VideoFill = send("DELETE", "videos/lookup_missing")

    /** `PUT /videos/{id}/details`: store details by hand (the player sets `fetched`). */
    suspend fun putVideoDetails(id: Long, d: VideoDetails) {
        call("PUT", url("videos/$id/details"), ApiJson.encodeToJsonElement(VideoDetails.serializer(), d.copy(fetched = null)) as JsonObject)
    }

    /** `DELETE /videos/{id}/details`. */
    suspend fun deleteVideoDetails(id: Long) {
        call("DELETE", url("videos/$id/details"))
    }

    /** `PUT /videos/{id}/poster`: [image] of type [mime] (JPEG or PNG) as the poster. */
    suspend fun putPoster(id: Long, image: ByteArray, mime: String) {
        call("PUT", url("videos/$id/poster"), raw = image.toRequestBody(mime.toMediaType()))
    }

    /** `POST /videos/rescan`: scan the video library again, in the background; 409 `busy` while a scan runs. */
    suspend fun rescanVideos() {
        call("POST", url("videos/rescan"))
    }

    /** `GET /lights`: settings for music, devices, groups, scenes and palettes. */
    suspend fun lights(): LightsInfo = get("lights")

    /** `PUT /lights`: lights following the music on or off, in [room] (group id), with [s]. */
    suspend fun putLights(enabled: Boolean, room: Long?, s: LightsSettings): LightsInfo {
        val body = ApiJson.encodeToJsonElement(LightsSettings.serializer(), s) as JsonObject
        return send("PUT", "lights", JsonObject(body + mapOf("enabled" to JsonPrimitive(enabled), "room" to (room?.let(::JsonPrimitive) ?: JsonNull))))
    }

    /** `POST /lights/identify`: blink each light named in [names] once, in order (1 to 32 names). */
    suspend fun identifyLights(names: List<String>) {
        call("POST", url("lights/identify"), buildJsonObject { put("lights", JsonArray(names.map(::JsonPrimitive))) })
    }

    /** `GET /lights/diagnostics`: what happened to the light commands. */
    suspend fun lightsDiagnostics(): LightsDiagnostics = get("lights/diagnostics")

    /** `POST /lights/diagnostics/reset`: counters back to 0. */
    suspend fun resetLightsDiagnostics(): LightsDiagnostics = send("POST", "lights/diagnostics/reset", buildJsonObject { })

    /** Debug mode: Zigbee problems arrive as `lights_problem` events (ends by itself after 30 minutes). */
    suspend fun lightsDebug(on: Boolean): LightsDiagnostics = send("POST", "lights/debug", buildJsonObject { put("on", on) })

    /** `POST /lights/test`: [kind] sync, rate or stop ([force] as for [play]). */
    suspend fun lightsTest(kind: String, force: Boolean = false): LightsDiagnostics =
        send("POST", "lights/test", buildJsonObject { put("kind", kind); put("force", force) })

    /** `POST /lights/permit-join`: let new devices join for [seconds] (0 stops). Admin. */
    suspend fun permitJoin(seconds: Int): LightsInfo = send("POST", "lights/permit-join", buildJsonObject { put("seconds", seconds) })

    /**
     * `POST /lights/control`: switch, dim or colour a light or group by name;
     * [brightness] 0…254, [hex] `#rrggbb`, [colorTemp] in mired. Null leaves
     * that part as it is.
     */
    suspend fun controlLight(target: String, on: Boolean? = null, brightness: Int? = null, hex: String? = null, colorTemp: Int? = null) {
        call("POST", url("lights/control"), buildJsonObject {
            put("target", target)
            on?.let { put("state", if (it) "ON" else "OFF") }
            brightness?.let { put("brightness", it.coerceIn(0, 254)) }
            hex?.let { put("color", buildJsonObject { put("hex", it) }) }
            colorTemp?.let { put("color_temp", it) }
        })
    }

    /** `PUT /lights/devices/{ieee}`: a new name. Admin. */
    suspend fun renameLightDevice(ieee: String, name: String): LightsInfo =
        send("PUT", "lights/devices/$ieee", buildJsonObject { put("name", name) })

    /** `PUT /lights/devices/{ieee}`: into a room (group ID), or out of all rooms (null). Admin. */
    suspend fun setLightDeviceRoom(ieee: String, room: Long?): LightsInfo =
        send("PUT", "lights/devices/$ieee", buildJsonObject { put("room", room?.let(::JsonPrimitive) ?: JsonNull) })

    /** `DELETE /lights/devices/{ieee}`: leave the network ([force]: forget it even if it does not answer). Admin. */
    suspend fun removeLightDevice(ieee: String, force: Boolean): LightsInfo =
        decode { call("DELETE", url("lights/devices/$ieee", "force" to force)) }

    /** `POST /lights/devices/{ieee}/bind`: bind a remote to prmp again (after it was asleep). Admin. */
    suspend fun bindRemote(ieee: String) {
        call("POST", url("lights/devices/$ieee/bind"))
    }

    /** `POST /lights/groups`: a group, or a room ([room]); [members] IEEE addresses. Admin; [LightsInfo.id] is the new one's. */
    suspend fun createLightGroup(name: String, room: Boolean, members: List<String>? = null): LightsInfo =
        send("POST", "lights/groups", buildJsonObject {
            put("name", name)
            put("room", room)
            members?.let { put("members", JsonArray(it.map(::JsonPrimitive))) }
        })

    /** `PUT /lights/groups/{id}`: null leaves a part as it is; [members] IEEE addresses. Admin. */
    suspend fun updateLightGroup(id: Long, name: String? = null, members: List<String>? = null, room: Boolean? = null): LightsInfo =
        send("PUT", "lights/groups/$id", buildJsonObject {
            name?.let { put("name", it) }
            members?.let { put("members", JsonArray(it.map(::JsonPrimitive))) }
            room?.let { put("room", it) }
        })

    /** `DELETE /lights/groups/{id}`. Admin. */
    suspend fun deleteLightGroup(id: Long): LightsInfo = send("DELETE", "lights/groups/$id")

    /** `POST /lights/groups/{group}/scenes`: the lights' state now as a scene; [LightsInfo.scene] is its id. */
    suspend fun saveScene(group: Long, name: String): LightsInfo =
        send("POST", "lights/groups/$group/scenes", buildJsonObject { put("name", name) })

    /** `PUT /lights/groups/{group}/scenes/{scene}`: rename, and with [capture] take the lights' state now. */
    suspend fun updateScene(group: Long, scene: Long, name: String? = null, capture: Boolean = false): LightsInfo =
        send("PUT", "lights/groups/$group/scenes/$scene", buildJsonObject {
            name?.let { put("name", it) }
            put("capture", capture)
        })

    /** `DELETE /lights/groups/{group}/scenes/{scene}`. */
    suspend fun deleteScene(group: Long, scene: Long): LightsInfo = send("DELETE", "lights/groups/$group/scenes/$scene")

    /** `POST /lights/groups/{group}/scenes/{scene}/recall`. */
    suspend fun recallScene(group: Long, scene: Long) {
        call("POST", url("lights/groups/$group/scenes/$scene/recall"))
    }

    /** `POST /lights/groups/{group}/next-scene`: the next scene ([step] 1) or the one before (−1), as a remote's arrows do. */
    suspend fun nextScene(group: Long, step: Int = 1): LightsInfo =
        send("POST", "lights/groups/$group/next-scene", buildJsonObject { put("step", step) })

    /**
     * `POST /lights/groups/{group}/atmosphere`: start or change a room's
     * atmosphere; [speed] and [depth] 0…1, [brightness] 1…254 (clamped);
     * null values come from the palette.
     */
    suspend fun startAtmosphere(group: Long, palette: String, speed: Float? = null, brightness: Int? = null, depth: Float? = null): LightsInfo =
        send("POST", "lights/groups/$group/atmosphere", buildJsonObject {
            put("palette", palette)
            speed?.let { put("speed", it.coerceIn(0f, 1f)) }
            brightness?.let { put("brightness", it.coerceIn(1, 254)) }
            depth?.let { put("depth", it.coerceIn(0f, 1f)) }
        })

    /** `DELETE /lights/groups/{group}/atmosphere`. */
    suspend fun stopAtmosphere(group: Long): LightsInfo = send("DELETE", "lights/groups/$group/atmosphere")

    private fun paletteBody(name: String?, colors: List<String>?, speed: Float?, brightness: Int?, depth: Float?) = buildJsonObject {
        name?.let { put("name", it) }
        colors?.let { put("colors", JsonArray(it.map(::JsonPrimitive))) }
        speed?.let { put("speed", it.coerceIn(0f, 1f)) }
        brightness?.let { put("brightness", it.coerceIn(1, 254)) }
        depth?.let { put("depth", it.coerceIn(0f, 1f)) }
    }

    /** `POST /lights/palettes`: [colors] as `#rrggbb`; [LightsInfo.palette] is the new one's id. */
    suspend fun createPalette(name: String, colors: List<String>, speed: Float, brightness: Int, depth: Float): LightsInfo =
        send("POST", "lights/palettes", paletteBody(name, colors, speed, brightness, depth))

    /** `PUT /lights/palettes/{id}`: null leaves a part as it is. */
    suspend fun updatePalette(id: String, name: String? = null, colors: List<String>? = null, speed: Float? = null, brightness: Int? = null, depth: Float? = null): LightsInfo =
        send("PUT", "lights/palettes/$id", paletteBody(name, colors, speed, brightness, depth))

    /** `DELETE /lights/palettes/{id}` (one prmp comes with can be restored). */
    suspend fun deletePalette(id: String): LightsInfo = send("DELETE", "lights/palettes/$id")

    /** `POST /lights/palettes[/{id}]/restore`: the palettes prmp comes with ([id]: only that one) return as they came. */
    suspend fun restorePalettes(id: String? = null): LightsInfo =
        send("POST", if (id == null) "lights/palettes/restore" else "lights/palettes/$id/restore")

    /** `PUT /lights/groups/{group}/shortcuts`: the palettes a room offers on the rooms overview, in order. */
    suspend fun setAtmosphereShortcuts(group: Long, palettes: List<String>): LightsInfo =
        send("PUT", "lights/groups/$group/shortcuts", buildJsonObject { put("palettes", JsonArray(palettes.map(::JsonPrimitive))) })

    private fun routineBody(r: LightRoutine) = buildJsonObject {
        put("name", r.name)
        put("enabled", r.enabled)
        put("rooms", JsonArray(r.rooms.map(::JsonPrimitive)))
        put("action", buildJsonObject {
            val a = r.action
            put("kind", a.kind)
            a.minutes?.let { put("minutes", it) }
            a.brightness?.let { put("brightness", it) }
            a.colorTemp?.let { put("color_temp", it) }
            a.startBrightness?.let { put("start_brightness", it) }
            a.scene?.let { put("scene", it) }
            a.palette?.let { put("palette", it) }
        })
        r.time?.let { put("time", it) }
        if (r.days.isNotEmpty()) put("days", JsonArray(r.days.map(::JsonPrimitive)))
        r.date?.let { put("date", it) }
        put("only_if_off", r.onlyIfOff)
        r.offAfter?.let { put("off_after", it) }
    }

    /** `POST /lights/routines`: a new routine; [LightsInfo.routine] is its ID. */
    suspend fun createRoutine(r: LightRoutine): LightsInfo = send("POST", "lights/routines", routineBody(r))

    /** `PUT /lights/routines/{id}`: the routine as it is now. */
    suspend fun updateRoutine(r: LightRoutine): LightsInfo = send("PUT", "lights/routines/${r.id}", routineBody(r))

    /** `DELETE /lights/routines/{id}`. */
    suspend fun deleteRoutine(id: Long): LightsInfo = send("DELETE", "lights/routines/$id")

    /** `POST /lights/routines/{id}/start`: now, by hand; [tryIt]: a short try, the lights put back after it. */
    suspend fun startRoutine(id: Long, tryIt: Boolean = false): LightsInfo =
        send("POST", "lights/routines/$id/start", buildJsonObject { put("try", tryIt) })

    /** `POST /lights/routines/{id}/stop`: the lights stay as they are (a try's are put back). */
    suspend fun stopRoutine(id: Long): LightsInfo = send("POST", "lights/routines/$id/stop", buildJsonObject { })

    /** `POST /lights/routines/{id}/skip`: skip the next run ([skip] false: run it after all). */
    suspend fun skipRoutine(id: Long, skip: Boolean): LightsInfo =
        send("POST", "lights/routines/$id/skip", buildJsonObject { put("skip", skip) })

    /**
     * `POST /video/select`: changes to the playing video; null leaves a part
     * as it is. [audio] and [sub]: a track id, "no" or "auto"; [chapter]
     * from 0; [title] a disc title; [picture] false switches the picture
     * off, the sound playing on (capability `video_picture`); the rest as in
     * [VideoView] (capability `video_view`). Answers nothing; a status event
     * follows.
     */
    suspend fun videoSelect(
        audio: String? = null,
        sub: String? = null,
        chapter: Int? = null,
        title: Long? = null,
        picture: Boolean? = null,
        deinterlace: String? = null,
        aspect: String? = null,
        zoom: String? = null,
        quality: String? = null,
        audioDelayMs: Long? = null,
        info: Boolean? = null,
    ) {
        call("POST", url("video/select"), buildJsonObject {
            deinterlace?.let { put("deinterlace", it) }
            aspect?.let { put("aspect", it) }
            zoom?.let { put("zoom", it) }
            quality?.let { put("quality", it) }
            audioDelayMs?.let { put("audio_delay_ms", it) }
            info?.let { put("info", it) }
            audio?.let { put("audio", it.toLongOrNull()?.let(::JsonPrimitive) ?: JsonPrimitive(it)) }
            sub?.let { put("sub", it.toLongOrNull()?.let(::JsonPrimitive) ?: JsonPrimitive(it)) }
            chapter?.let { put("chapter", it) }
            title?.let { put("title", it) }
            picture?.let { put("picture", it) }
        })
    }

    // ---- queue ----
    /** `GET /queue`: the music queue with its version. */
    suspend fun queue(): Queue = get("queue")
    /**
     * `POST /queue`: add [tracks] or [album] as [mode] says; [play] starts the
     * first added. Item ids of one addition are consecutive from
     * [QueueAddResult.firstItem].
     */
    suspend fun queueAdd(
        tracks: List<Long> = emptyList(),
        album: String? = null,
        mode: AddMode = AddMode.END,
        play: Boolean = false,
        force: Boolean = false,
    ): QueueAddResult = decode {
        call("POST", url("queue"), buildJsonObject {
            putJsonArray("tracks") { tracks.forEach { add(kotlinx.serialization.json.JsonPrimitive(it)) } }
            album?.let { put("album", it) }
            put("mode", mode.wire)
            put("play", play)
            put("force", force)
        })
    }
    /** `DELETE /queue/{itemId}`. */
    suspend fun queueRemove(itemId: Long) { call("DELETE", url("queue/$itemId")) }
    /** `POST /queue/move`: item [itemId] to [toIndex], an index in play order (shuffled while shuffle is on) without the item. */
    suspend fun queueMove(itemId: Long, toIndex: Int) {
        call("POST", url("queue/move"), buildJsonObject { put("item_id", itemId); put("to_index", toIndex) })
    }
    /** `DELETE /queue`. */
    suspend fun queueClear() { call("DELETE", url("queue")) }

    // ---- library ----
    /** `GET /library/stats`: how many tracks, albums and artists. */
    suspend fun stats(): LibraryStats = get("library/stats")
    /** `GET /library/artists`: album artists, a page of [limit] from [offset]. */
    suspend fun artists(offset: Int, limit: Int = 200): Page<Artist> =
        get("library/artists", "offset" to offset, "limit" to limit)
    /** `GET /library/albums`: a page of [limit] from [offset], sorted by [sort]; [artist] only that album artist's. */
    suspend fun albums(offset: Int, limit: Int = 200, sort: AlbumSort = AlbumSort.ARTIST, artist: String? = null): Page<Album> =
        get("library/albums", "offset" to offset, "limit" to limit, "sort" to sort.wire, "artist" to artist)
    /** `GET /library/albums/{id}`: the album with its tracks. */
    suspend fun album(id: String): AlbumDetail = get("library/albums/$id")

    // ---- pictures of artists ----
    /** `GET /library/artists/image`: the artist's picture ([fanart]: its backdrop); [version] changes with it, for the cache. */
    fun artistImageUrl(name: String, size: Int, version: Long, fanart: Boolean = false): String =
        url("library/artists/image", "name" to name, "size" to size, "fanart" to if (fanart) true else null, "v" to version).toString()
    /** `GET /library/artist`: one album artist and where its picture is from. */
    suspend fun artist(name: String): ArtistInfo = get("library/artist", "name" to name)
    /**
     * `POST /library/artists/image/lookup` (slow): the player downloads a
     * picture ([mbid], [file]: picked from [artistCandidates]). 404
     * `no_picture`, 409 `ambiguous`, 503 `downloads_off`, 502 `download_failed`.
     */
    suspend fun lookupArtistImage(name: String, mbid: String? = null, file: String? = null): ArtistLookup =
        decode {
            call(
                "POST", url("library/artists/image/lookup"),
                buildJsonObject { put("name", name); mbid?.let { put("mbid", it) }; file?.let { put("file", it) } },
                slow = true,
            )
        }
    /** `GET /library/artists/image/candidates` (slow): pictures to choose from. */
    suspend fun artistCandidates(name: String, mbid: String? = null): List<ArtistCandidate> =
        decode<ArtistCandidates> { call("GET", url("library/artists/image/candidates", "name" to name, "mbid" to mbid), slow = true) }.candidates
    /** `GET /library/artists/image/preview`: a candidate's picture. */
    fun artistPreviewUrl(file: String): String = url("library/artists/image/preview", "file" to file).toString()
    /** `DELETE /library/artists/image`: forget a downloaded picture (one from the folder stays). */
    suspend fun removeArtistImage(name: String) { call("DELETE", url("library/artists/image", "name" to name)) }
    /** `POST /library/artists/images_missing`: start the job that downloads all missing pictures (or join it). */
    suspend fun artistImagesMissing(): ArtistFill = send("POST", "library/artists/images_missing")
    /** `GET /library/artists/images_missing`: how the job is doing (also `artist_images` events). */
    suspend fun artistImagesMissingState(): ArtistFill = get("library/artists/images_missing")
    /** `DELETE /library/artists/images_missing`: stop the job. */
    suspend fun cancelArtistImagesMissing(): ArtistFill = send("DELETE", "library/artists/images_missing")
    /** `GET /library/search`: albums and tracks matching [q], at most [limit] of each. */
    suspend fun search(q: String, limit: Int = 50): SearchResult = get("library/search", "q" to q, "limit" to limit)
    /** `POST /library/rescan`: scan the music library again (`library` events report it). */
    suspend fun rescan() { call("POST", url("library/rescan")) }
    /** `GET /library/tracks/{id}`: the track and all its tags. */
    suspend fun track(id: Long): TrackDetail = get("library/tracks/$id")
    /** `GET /library/mbid/{mbid}`: what the library has for a MusicBrainz ID. */
    suspend fun byMbid(mbid: String): MbidMatches = get("library/mbid/$mbid")

    /** `GET /library/catalog`: the compact library catalogue (raw JSON, see `smart.Catalog`); `{"unchanged":true}` if [have] is still current. */
    suspend fun catalog(have: String? = null): String = call("GET", url("library/catalog", "version" to have))
    /** `GET /library/tracks/{id}/lyrics`: from the library or the shared cache. */
    suspend fun lyrics(trackId: Long): PlayerLyrics = get("library/tracks/$trackId/lyrics")
    /** `PUT /library/tracks/{id}/lyrics`: store a looked-up result in the shared cache (text null: none found). */
    suspend fun putLyrics(trackId: Long, l: io.github.hofheinz.prmp.data.LyricsData) {
        send<JsonObject>("PUT", "library/tracks/$trackId/lyrics", buildJsonObject {
            put("text", l.text?.let(::JsonPrimitive) ?: JsonNull)
            put("synced", l.synced)
            put("instrumental", l.instrumental)
            put("source", l.source)
        })
    }
    /** `DELETE /library/tracks/{id}/lyrics`: forget the cached result. */
    suspend fun deleteLyrics(trackId: Long) { call("DELETE", url("library/tracks/$trackId/lyrics")) }
    /** `DELETE /lyrics`: clear the whole lyrics cache. */
    suspend fun clearLyrics() { call("DELETE", url("lyrics")) }

    // ---- playlists ----
    /** `GET /playlists`. */
    suspend fun playlists(): List<PlaylistSummary> = get<PlaylistList>("playlists").playlists
    /** `GET /playlists/{id}`: with its entries resolved in the library. */
    suspend fun playlist(id: Long): PlaylistDetail = get("playlists/$id")

    /** What a playlist call takes: [tracks], an [album] or the queue. */
    private fun JsonObjectBuilder.source(tracks: List<Long>, album: String?, fromQueue: Boolean) {
        putJsonArray("tracks") { tracks.forEach { add(JsonPrimitive(it)) } }
        album?.let { put("album", it) }
        if (fromQueue) put("from_queue", true)
    }

    /** `POST /playlists`: a new playlist, empty or from tracks, an album or the queue. */
    suspend fun createPlaylist(name: String, tracks: List<Long> = emptyList(), album: String? = null, fromQueue: Boolean = false): PlaylistSummary =
        send("POST", "playlists", buildJsonObject { put("name", name); source(tracks, album, fromQueue) })
    /** `PUT /playlists/{id}`. */
    suspend fun renamePlaylist(id: Long, name: String): PlaylistSummary =
        send("PUT", "playlists/$id", buildJsonObject { put("name", name) })
    /** `DELETE /playlists/{id}`. */
    suspend fun deletePlaylist(id: Long) { call("DELETE", url("playlists/$id")) }
    /**
     * `POST /playlists/{id}/entries`: insert at [position] (null: at the end).
     * With [version], 412 `version_conflict` if the playlist changed since.
     */
    suspend fun playlistAdd(
        id: Long,
        tracks: List<Long> = emptyList(),
        album: String? = null,
        fromQueue: Boolean = false,
        position: Int? = null,
        version: Long? = null,
    ): PlaylistSummary =
        send("POST", "playlists/$id/entries", buildJsonObject { source(tracks, album, fromQueue); position?.let { put("position", it) } }, version)
    /** `PUT /playlists/{id}/entries`: the entries replaced ([version] as for [playlistAdd]). */
    suspend fun playlistReplace(id: Long, tracks: List<Long> = emptyList(), fromQueue: Boolean = false, version: Long? = null): PlaylistSummary =
        send("PUT", "playlists/$id/entries", buildJsonObject { source(tracks, null, fromQueue) }, version)
    /** `DELETE /playlists/{id}/entries/{index}` ([version] as for [playlistAdd]). */
    suspend fun playlistRemove(id: Long, index: Int, version: Long? = null): PlaylistSummary =
        decode { call("DELETE", url("playlists/$id/entries/$index"), version = version) }
    /** `POST /playlists/{id}/move`: entry [from] to [to] ([version] as for [playlistAdd]). */
    suspend fun playlistMove(id: Long, from: Int, to: Int, version: Long? = null): PlaylistSummary =
        send("POST", "playlists/$id/move", buildJsonObject { put("from", from); put("to", to) }, version)
    /** `POST /playlists/{id}/queue`: add to the queue as [mode] says; [play] starts it. */
    suspend fun playlistQueue(id: Long, mode: AddMode, play: Boolean = false, force: Boolean = false): PlaylistQueueResult =
        send("POST", "playlists/$id/queue", buildJsonObject { put("mode", mode.wire); put("play", play); put("force", force) })
    /** `GET /playlists/{id}/m3u8`: the playlist as an M3U8 file (text). */
    suspend fun exportPlaylist(id: Long): String = call("GET", url("playlists/$id/m3u8"))
    /** `POST /playlists/import`: an M3U8 file as a new playlist named [name] (null: from the file). */
    suspend fun importPlaylist(text: String, name: String?): ImportResult =
        decode { call("POST", url("playlists/import", "name" to name), raw = text.toRequestBody(M3U_TYPE)) }

    // ---- favourites ----
    /** `GET /favorites`: tracks, albums and artists. */
    suspend fun favorites(): Favorites = get("favorites")
    /** `PUT /favorites/{kind}/{id}`; [id]: track ID, album ID or artist name. */
    suspend fun setFavorite(kind: FavKind, id: String) { call("PUT", favUrl(kind, id)) }
    /** `DELETE /favorites/{kind}/{id}`; [id]: a favourite key or a library ID. */
    suspend fun removeFavorite(kind: FavKind, id: String) { call("DELETE", favUrl(kind, id)) }

    /** Keys and names may contain slashes: one encoded path segment. */
    private fun favUrl(kind: FavKind, id: String): HttpUrl =
        base.newBuilder().addPathSegment("favorites").addPathSegment(kind.wire).addPathSegment(id).build()

    // ---- metadata folder ----
    /** `GET /metadata/musicbrainz/{kind}/{id}`: a MusicBrainz page fetched before by some device (JSON); null: not yet. */
    suspend fun mbPage(kind: String, id: String): String? = try {
        call("GET", url("metadata/musicbrainz/$kind/$id"))
    } catch (e: ApiException) {
        if (e.status == 404) null else throw e
    }
    /** `PUT /metadata/musicbrainz/{kind}/{id}`: keep a fetched page for all devices. */
    suspend fun putMbPage(kind: String, id: String, json: String) {
        call("PUT", url("metadata/musicbrainz/$kind/$id"), raw = json.toRequestBody(JSON_TYPE))
    }
    /** `GET /lyrics/missing`: tracks nobody has looked up lyrics for yet. */
    suspend fun lyricsMissing(): List<Track> = get<TrackList>("lyrics/missing").tracks

    // ---- live TV ----
    /** `GET /tv/channels`: all channels in list order, with now and next from the guide. */
    suspend fun channels(): ChannelList = get("tv/channels")
    /** `POST /tv/channels/import`: a playlist's channels added to the list ([add]: those not in it yet), or as the list. Admin. */
    suspend fun importChannels(m3u: String, add: Boolean): ChannelImport =
        decode { call("POST", url("tv/channels/import", "mode" to if (add) "add" else "replace"), raw = m3u.toRequestBody(M3U_TYPE)) }
    /**
     * `POST /tv/channels/import?url=`: the player downloads the playlist at
     * [address] (http or https) and takes its channels as [importChannels]
     * does; 503 `downloads_off`, 502 `download_failed`. Admin.
     */
    suspend fun importChannelsFrom(address: String, add: Boolean): ChannelImport =
        decode {
            call(
                "POST",
                url("tv/channels/import", "mode" to if (add) "add" else "replace", "url" to address),
                raw = ByteArray(0).toRequestBody(M3U_TYPE),
            )
        }
    /** `PUT /tv/channels/{id}`: hide or show a channel. Admin. */
    suspend fun setChannelHidden(id: Long, hidden: Boolean) {
        call("PUT", url("tv/channels/$id"), buildJsonObject { put("hidden", hidden) })
    }
    /** `POST /tv/channels`: one channel at list place [index] (none: at the end). Admin. */
    suspend fun addChannel(e: ChannelEdit, index: Int? = null): Channel =
        send<ChannelAdded>("POST", "tv/channels", buildJsonObject {
            put("name", e.name); put("url", e.url)
            e.group.takeIf { it.isNotBlank() }?.let { put("group", it) }
            e.epgId.takeIf { it.isNotBlank() }?.let { put("epg_id", it) }
            e.logo.takeIf { it.isNotBlank() }?.let { put("logo", it) }
            index?.let { put("index", it) }
        }).channel
    /** `PUT /tv/channels/{id}`: change a channel (empty group, guide id or logo: removed). Admin. */
    suspend fun editChannel(id: Long, e: ChannelEdit) {
        call("PUT", url("tv/channels/$id"), buildJsonObject {
            put("name", e.name); put("url", e.url); put("group", e.group); put("epg_id", e.epgId); put("logo", e.logo)
        })
    }
    /** `DELETE /tv/channels/{id}`. Admin. */
    suspend fun removeChannel(id: Long) { call("DELETE", url("tv/channels/$id")) }
    /** `POST /tv/channels/{id}/move` to [to] (its index in the list without it). Admin. */
    suspend fun moveChannel(id: Long, to: Int) {
        call("POST", url("tv/channels/$id/move"), buildJsonObject { put("to", to) })
    }
    /** `GET /tv/guide/channels`: the guide's channels, to pair a channel with one by hand. */
    suspend fun guideChannels(): GuideChannels = get("tv/guide/channels")

    /** `GET /tv/guide`: programmes of channel [id] between [from] and [to] (Unix seconds; default: 3 h ago to 8 days ahead). */
    suspend fun guide(id: Long, from: Long? = null, to: Long? = null): ChannelGuide =
        get("tv/guide", "channel" to id, "from" to from, "to" to to)
    /** `GET /tv/guide/day` (capability `tv_guide_day`, 0.8.51): what all visible channels show between [from] and [to] (Unix seconds). */
    suspend fun guideDay(from: Long, to: Long): GuideDay = get("tv/guide/day", "from" to from, "to" to to)
    /** `GET /tv/guide/search` (same capability): programmes to come with all words of [query]. */
    suspend fun searchGuide(query: String): GuideHits = get("tv/guide/search", "q" to query)
    /** `PUT /tv/guide` (players before 0.6.14): [json] `{"source":…,"channels":{"<channel id>":[programme…]}}`. */
    suspend fun putGuide(json: ByteArray): GuideStats =
        decode { call("PUT", url("tv/guide"), raw = json.toRequestBody(JSON_TYPE)) }
    /** `DELETE /tv/guide`: remove the stored guide. Admin. */
    suspend fun deleteGuide() { call("DELETE", url("tv/guide")) }

    /** `GET /tv/guide/source`: where the player fetches its guide (0.6.14, capability `tv_guide_source`). */
    suspend fun guideSource(): GuideSource = get("tv/guide/source")
    /** `PUT /tv/guide/source`, admin: change what is given ([url] "" removes the address). */
    suspend fun setGuideSource(
        url: String? = null,
        auto: Boolean? = null,
        everyHours: Int? = null,
        ard: Boolean? = null,
        dvb: Boolean? = null,
        smallImages: Boolean? = null,
        smallImagesChannels: Int? = null,
    ): GuideSource =
        send("PUT", "tv/guide/source", buildJsonObject {
            url?.let { put("url", it) }
            auto?.let { put("auto", it) }
            everyHours?.let { put("every_hours", it) }
            ard?.let { put("ard", it) }
            dvb?.let { put("dvb", it) }
            smallImages?.let { put("small_images", it) }
            smallImagesChannels?.let { put("small_images_channels", it) }
        })
    /** `GET /tv/guide/images/{id}`: a programme's small picture ([Programme.smallImage]). */
    fun guideImageUrl(id: String): String = url("tv/guide/images/$id").toString()
    /** `GET /tv/guide/mediathek` (capability `guide_mediathek`, 0.8.29): a programme's video in the ARD Mediathek, to play. */
    suspend fun guideMediathek(id: String): OnlineItem = get("tv/guide/mediathek", "id" to id)
    /** `POST /tv/guide/update`, admin: the player fetches its guide now, in the background (`tv_guide` events). */
    suspend fun updateGuide(): GuideSource = send("POST", "tv/guide/update")

    /** `POST /tv/play`: channel [id], or the channel [number], or one [step] up (1) or down (−1); none: the last one. */
    suspend fun tvPlay(
        id: Long? = null,
        number: Int? = null,
        step: Int? = null,
        previous: Boolean = false,
        force: Boolean = false,
    ): PlayerStatus =
        send("POST", "tv/play", buildJsonObject {
            id?.let { put("channel", it) }
            number?.let { put("number", it) }
            step?.let { put("step", it) }
            if (previous) put("previous", true)
            put("force", force)
        })

    // ---- teletext (0.8.16, capability `teletext`) ----
    /** `GET /tv/teletext`: the teletext of [channel] (null: the one playing), started if need be. */
    suspend fun teletext(channel: Long? = null): TeletextInfo = get("tv/teletext", "channel" to channel)
    /** `GET /tv/teletext/page/{n}`: page [number], subpage [sub] (null: the newest). */
    suspend fun teletextPage(number: Int, channel: Long? = null, sub: Int? = null): TeletextPage =
        get("tv/teletext/page/$number", "channel" to channel, "sub" to sub)
    /** `GET /tv/teletext/step`: the page after ([up]) or before [from] that there is. */
    suspend fun teletextStep(from: Int, up: Boolean, channel: Long? = null): TeletextStep =
        get("tv/teletext/step", "channel" to channel, "from" to from, "dir" to if (up) "up" else "down")
    /** `POST /tv/teletext/show`: the page on the TV, on black ([mix] false) or over the picture. */
    suspend fun teletextShow(page: Int?, sub: Int? = null, mix: Boolean = false): TeletextShowResult =
        send("POST", "tv/teletext/show", buildJsonObject {
            page?.let { put("page", it) }
            sub?.let { put("sub", it) }
            put("mode", if (mix) "mix" else "page")
        })
    /** `POST /tv/teletext/hide`: teletext off the TV. */
    suspend fun teletextHide(): TeletextShowResult = send("POST", "tv/teletext/hide")

    // ---- the keys of remote controls (0.8.47, capability `keys`) ----
    /** `GET /keys`: what they do and can do, in words of [lang]. */
    suspend fun keys(lang: String): RemoteKeys = get("keys", "lang" to lang)
    /**
     * `PUT /keys`: [assign] keys to actions (null: no longer), and set the
     * waiting times in seconds; what is null stays.
     */
    suspend fun setKeys(lang: String, assign: Map<String, String?> = emptyMap(), numberWait: Double? = null, longPress: Double? = null): RemoteKeys =
        decode { call("PUT", url("keys", "lang" to lang), buildJsonObject {
            put("assign", buildJsonObject { assign.forEach { (k, v) -> put(k, v) } })
            numberWait?.let { put("number_wait", it) }
            longPress?.let { put("long_press", it) }
        }) }
    /** `POST /keys/learn`: the next key pressed on a remote control within [wait] seconds; it does nothing else. */
    suspend fun learnKey(lang: String, wait: Int = 30): LearntKey =
        decode { call("POST", url("keys/learn", "lang" to lang), buildJsonObject { put("wait", wait) }, slow = true) }

    // ---- information pages (0.8.40, capability `info_pages`) ----
    /** `GET /info`: the pages as they are set up. */
    suspend fun info(): InfoSettings = get("info")
    /** `PUT /info` (admin): what is not null replaces what is there; [fuelKey] "" removes the key. */
    suspend fun setInfo(pages: List<InfoPage>? = null, closeAfter: Int? = null, fuelKey: String? = null): InfoSettings =
        send("PUT", "info", buildJsonObject {
            pages?.let { put("pages", ApiJson.encodeToJsonElement(serializer<List<InfoPage>>(), it)) }
            closeAfter?.let { put("close_after", it) }
            fuelKey?.let { put("fuel_key", it) }
        })
    /** `POST /info/show`: a page on the TV, or one item of it in full. */
    suspend fun infoShow(page: Int, item: Int? = null, view: Int? = null, step: Int = 0, force: Boolean = false): PlayerStatus =
        send("POST", "info/show", buildJsonObject {
            put("page", page)
            item?.let { put("item", it) }
            view?.let { put("view", it) }
            put("step", step)
            put("force", force)
        })
    /** `POST /info/hide`: the information page off the TV. */
    suspend fun infoHide(): PlayerStatus = send("POST", "info/hide")
    /** `GET /info/views`: the tiles of a page and, with [item], its views; waits a while for data not there yet. */
    suspend fun infoViews(page: Int, item: Int?, lang: String): InfoViews =
        get("info/views", "page" to page, "item" to item, "lang" to lang)
    /** `GET /info/image`: a page, or one item of it, as a picture (PNG) [width] pixels wide. */
    suspend fun infoImage(page: Int, item: Int?, view: Int?, step: Int, lang: String, width: Int): ByteArray =
        withContext(Dispatchers.IO) {
            val u = url("info/image", "page" to page, "item" to item, "view" to view, "step" to step, "lang" to lang, "width" to width)
            http.newCall(Request.Builder().url(u).build()).execute().use {
                if (!it.isSuccessful) it.bodyOrThrow()
                it.body.bytes()
            }
        }
    /** `GET /info/places`: places by name or postal code. */
    suspend fun infoPlaces(q: String, lang: String): InfoPlaces = get("info/places", "q" to q, "lang" to lang)
    /** `GET /info/leagues`: the football leagues there are. */
    suspend fun infoLeagues(): InfoLeagues = get("info/leagues")
    /** `GET /info/leagues/{key}/teams`: the names of a league's teams. */
    suspend fun infoTeams(league: String): InfoTeams = get("info/leagues/$league/teams")

    // ---- online videos ----
    /** `GET /online/search`: videos, or ([kind] "playlist") online playlists; [source] "mediathek": the broadcasters' Mediatheken. */
    suspend fun onlineSearch(q: String, kind: String = "video", limit: Int? = null, source: String = "youtube"): OnlineSearch =
        get("online/search", "q" to q, "kind" to kind, "limit" to limit, "source" to source)
    /** `GET /online/picture`: the picture of a Mediathek programme's [page], fetched by the player. */
    fun onlinePictureUrl(page: String): String = url("online/picture", "page" to page).toString()
    /** `GET /online/resolve` (slow): what an address is, a video or a playlist with its videos. */
    suspend fun onlineResolve(url: String): OnlineResolved =
        decode { call("GET", url("online/resolve", "url" to url), slow = true) }

    /** [items] as the JSON array [name], without the fields the player does not keep. */
    private fun JsonObjectBuilder.items(name: String, items: List<OnlineItem>) {
        put(name, ApiJson.encodeToJsonElement(kotlinx.serialization.builtins.ListSerializer(OnlineItem.serializer()), items.map(::sendable)))
    }

    /** Only what the player keeps (not favourite ids, resume positions, …). */
    private fun sendable(i: OnlineItem) = i.copy(resumeMs = null, favId = null, played = null)

    /** `POST /online/play`: [item] (an online playlist: all its videos). */
    suspend fun onlinePlay(item: OnlineItem, resume: Boolean = true, force: Boolean = false): PlayerStatus =
        send("POST", "online/play", buildJsonObject {
            put("item", ApiJson.encodeToJsonElement(OnlineItem.serializer(), sendable(item)))
            put("resume", resume)
            put("force", force)
        })
    /** `POST /online/play`: an address the player looks up first (a video, or a playlist's videos). */
    suspend fun onlinePlayUrl(url: String, force: Boolean = false): PlayerStatus =
        send("POST", "online/play", buildJsonObject { put("url", url); put("force", force) })
    /**
     * `POST /online/play`: [entries] from [index], as a list called [name]; [isPlaylist] for an online
     * playlist's videos (they then follow each other with autoplay), not for search results and the like.
     */
    suspend fun onlinePlayList(
        entries: List<OnlineItem>,
        index: Int,
        name: String?,
        resume: Boolean = true,
        force: Boolean = false,
        isPlaylist: Boolean = false,
    ): PlayerStatus =
        send("POST", "online/play", buildJsonObject {
            items("entries", entries)
            put("index", index)
            name?.let { put("name", it) }
            if (isPlaylist) put("is_playlist", true)
            put("resume", resume)
            put("force", force)
        })
    /** `POST /online/play`: one of the player's online playlists from [index]. */
    suspend fun onlinePlayPlaylist(id: Long, index: Int = 0, resume: Boolean = true, force: Boolean = false): PlayerStatus =
        send("POST", "online/play", buildJsonObject { put("playlist", id); put("index", index); put("resume", resume); put("force", force) })

    /** `GET /online/favorites`. */
    suspend fun onlineFavorites(): List<OnlineItem> = get<OnlineFavorites>("online/favorites").favorites
    /** `POST /online/favorites`: answers the favourite with its [OnlineItem.favId]. */
    suspend fun addOnlineFavorite(item: OnlineItem): OnlineItem =
        decode { call("POST", url("online/favorites"), ApiJson.encodeToJsonElement(OnlineItem.serializer(), sendable(item)) as JsonObject) }
    /** `DELETE /online/favorites/{favId}`. */
    suspend fun removeOnlineFavorite(favId: Long) { call("DELETE", url("online/favorites/$favId")) }

    /** `GET /online/playlists`. */
    suspend fun onlinePlaylists(): List<OnlinePlaylistInfo> = get<OnlinePlaylists>("online/playlists").playlists
    /** `GET /online/playlists/{id}`: with its entries. */
    suspend fun onlinePlaylist(id: Long): OnlinePlaylistDetail = get("online/playlists/$id")
    /** `POST /online/playlists`: a new playlist with [entries]. */
    suspend fun createOnlinePlaylist(name: String, entries: List<OnlineItem> = emptyList()): OnlinePlaylistInfo =
        send("POST", "online/playlists", buildJsonObject { put("name", name); items("entries", entries) })
    /** `POST /online/playlists` (slow): keep the online playlist at [source] as one of ours (named [name], else as it is online). */
    suspend fun saveOnlinePlaylist(source: String, name: String? = null): OnlinePlaylistInfo =
        decode { call("POST", url("online/playlists"), buildJsonObject { put("source", source); name?.let { put("name", it) } }, slow = true) }
    /** `POST /online/playlists/{id}/update` (slow): fetch a playlist kept from an online one anew. */
    suspend fun updateOnlinePlaylist(id: Long): OnlinePlaylistInfo =
        decode { call("POST", url("online/playlists/$id/update"), slow = true) }
    /** `PUT /online/playlists/{id}`. */
    suspend fun renameOnlinePlaylist(id: Long, name: String): OnlinePlaylistInfo =
        send("PUT", "online/playlists/$id", buildJsonObject { put("name", name) })
    /** `DELETE /online/playlists/{id}`. */
    suspend fun deleteOnlinePlaylist(id: Long) { call("DELETE", url("online/playlists/$id")) }
    /** `POST /online/playlists/{id}/entries` at [index] (null: at the end); [version] as for [playlistAdd]. */
    suspend fun onlinePlaylistAdd(id: Long, entries: List<OnlineItem>, index: Int? = null, version: Long? = null): OnlinePlaylistInfo =
        send("POST", "online/playlists/$id/entries", buildJsonObject { items("entries", entries); index?.let { put("index", it) } }, version)
    /** `DELETE /online/playlists/{id}/entries/{index}`; [version] as for [playlistAdd]. */
    suspend fun onlinePlaylistRemove(id: Long, index: Int, version: Long? = null): OnlinePlaylistInfo =
        decode { call("DELETE", url("online/playlists/$id/entries/$index"), version = version) }
    /** `POST /online/playlists/{id}/move`: entry [from] to [to]; [version] as for [playlistAdd]. */
    suspend fun onlinePlaylistMove(id: Long, from: Int, to: Int, version: Long? = null): OnlinePlaylistInfo =
        send("POST", "online/playlists/$id/move", buildJsonObject { put("from", from); put("to", to) }, version)

    /** `GET /online/history`: online videos played, newest first. */
    suspend fun onlineHistory(): List<OnlineItem> = get<OnlineHistory>("online/history").history
    /** `DELETE /online/history`: forget one video ([url]) of the history, or all of it. */
    suspend fun clearOnlineHistory(url: String? = null) { call("DELETE", url("online/history", "url" to url)) }

    // ---- web pages ----
    /** `GET /web/bookmarks` (capability `web`), in their order. */
    suspend fun webBookmarks(): List<WebBookmark> = get<WebBookmarks>("web/bookmarks").bookmarks

    /** What the player keeps of [b] (not its id). */
    private fun bookmarkJson(b: WebBookmark) = buildJsonObject {
        put("name", b.name); put("url", b.url); put("fullscreen", b.fullscreen); put("play", b.play); put("start", b.start)
    }

    /** `POST /web/bookmarks`: answers the bookmark with its id. */
    suspend fun addWebBookmark(b: WebBookmark): WebBookmark = send("POST", "web/bookmarks", bookmarkJson(b))
    /** `PUT /web/bookmarks/{id}` with [b]'s id. */
    suspend fun changeWebBookmark(b: WebBookmark): WebBookmark = send("PUT", "web/bookmarks/${b.id}", bookmarkJson(b))
    /** `DELETE /web/bookmarks/{id}`. */
    suspend fun removeWebBookmark(id: Long) { call("DELETE", url("web/bookmarks/$id")) }
    /** `POST /web/bookmarks/{id}/move` to [to] (its index in the list without it). */
    suspend fun moveWebBookmark(id: Long, to: Int) { call("POST", url("web/bookmarks/$id/move"), buildJsonObject { put("to", to) }) }

    /** `POST /web/play`: open a bookmark, or an address (neither: the page opened last) on the TV; [force] as for [play]. */
    suspend fun webOpen(bookmark: Long? = null, address: String? = null, force: Boolean = false): PlayerStatus =
        send("POST", "web/play", buildJsonObject { bookmark?.let { put("bookmark", it) }; address?.let { put("url", it) }; put("force", force) })

    /**
     * `POST /web/input`: one input to the open page, [input] holding exactly
     * one of `text`, `key` (a DOM key name: "Enter", "ArrowLeft", …),
     * `navigate` (an address), `back`, `reload`, `zoom`, or the touchpad's
     * `move`, `click`, `button` and `scroll` (those go through [webPad]).
     * Answers the kind of text field the focus is in afterwards ("text",
     * "password") or null, so the keyboard can open for it. 404 `web_off`
     * without web pages, 404 `not_found` with no page open, 400 for a bad
     * input.
     */
    suspend fun webInput(input: JsonObject): String? =
        (ApiJson.parseToJsonElement(call("POST", url("web/input"), input)) as? JsonObject)
            ?.get("field")?.let { it as? JsonPrimitive }?.takeIf { it.isString }?.content

    /**
     * `POST /web/input` with `zoom` (0.8.5): the page's size, the browser's
     * zoom remembered for the site; [step] "in", "out", "reset" (back to the
     * default) or "get". Answers the zoom in percent, null from a player
     * that does not say.
     */
    suspend fun webZoom(step: String): Int? =
        (ApiJson.parseToJsonElement(call("POST", url("web/input"), buildJsonObject { put("zoom", step) })) as? JsonObject)
            ?.get("zoom")?.let { it as? JsonPrimitive }?.content?.toIntOrNull()

    /**
     * `POST /web/watch`: the player takes the video chosen on the page over
     * (full screen, or its stream to mpv). Errors when there is no video or
     * stream on the page yet.
     */
    suspend fun webWatch(): PlayerStatus = send("POST", "web/watch")
    /** [webInput] shortcuts: type [text], press [key], open [address], go back or forward, reload. */
    suspend fun webText(text: String) = webInput(buildJsonObject { put("text", text) })
    suspend fun webKey(key: String) = webInput(buildJsonObject { put("key", key) })
    suspend fun webNavigate(address: String) = webInput(buildJsonObject { put("navigate", address) })
    suspend fun webBack() = webInput(buildJsonObject { put("back", true) })
    suspend fun webForward() = webInput(buildJsonObject { put("forward", true) })
    suspend fun webReload() = webInput(buildJsonObject { put("reload", true) })
    /** `POST /web/fullscreen`: the page's video into full screen or out of it. */
    suspend fun webFullscreen(on: Boolean) { call("POST", url("web/fullscreen"), buildJsonObject { put("on", on) }) }

    // ---- internet radio ----
    /** `GET /radio/search`: the station directory (radio-browser.info, through the player); 503 `downloads_off`, 502 `download_failed`. */
    suspend fun radioSearch(q: String, country: String? = null, tag: String? = null, limit: Int? = null): RadioSearch =
        get("radio/search", "q" to q, "country" to country, "tag" to tag, "limit" to limit)

    /** Only what the player keeps of a station (not favourite ids, …). */
    private fun sendable(s: RadioStation) = s.copy(favId = null, hasLogo = false, played = null)
    private fun stationJson(s: RadioStation) = ApiJson.encodeToJsonElement(RadioStation.serializer(), sendable(s)) as JsonObject

    /** `GET /radio/stations`: the favourite stations, in order. */
    suspend fun radioFavorites(): List<RadioStation> = get<RadioStations>("radio/stations").stations
    /** `POST /radio/stations` at [index] (null: at the end); a station already there is updated. */
    suspend fun addRadioFavorite(s: RadioStation, index: Int? = null): RadioStation =
        send("POST", "radio/stations", JsonObject(stationJson(s) + listOfNotNull(index?.let { "index" to JsonPrimitive(it) })))
    /** `PUT /radio/stations/{favId}`: rename or change the address; null leaves it. */
    suspend fun changeRadioFavorite(favId: Long, name: String? = null, url: String? = null): RadioStation =
        send("PUT", "radio/stations/$favId", buildJsonObject { name?.let { put("name", it) }; url?.let { put("url", it) } })
    /** `DELETE /radio/stations/{favId}`. */
    suspend fun removeRadioFavorite(favId: Long) { call("DELETE", url("radio/stations/$favId")) }
    /** `POST /radio/stations/{favId}/move` to [to] (its index in the list without it); answers the new order. */
    suspend fun moveRadioFavorite(favId: Long, to: Int): List<RadioStation> =
        send<RadioStations>("POST", "radio/stations/$favId/move", buildJsonObject { put("to", to) }).stations
    /** `GET /radio/stations/{favId}/logo`: a favourite's logo, kept by the player. */
    fun radioLogoUrl(favId: Long): String = url("radio/stations/$favId/logo").toString()

    /** `GET /radio/recent`: the last stations played (up to 20), newest first. */
    suspend fun radioRecent(): List<RadioStation> = get<RadioRecent>("radio/recent").recent
    /** `DELETE /radio/recent`: forget one station ([url]) of the recent list, or all of them. */
    suspend fun clearRadioRecent(url: String? = null) { call("DELETE", url("radio/recent", "url" to url)) }

    /** `POST /radio/play`: a favourite; [force] as for [play]. */
    suspend fun radioPlayFavorite(favId: Long, force: Boolean = false): PlayerStatus =
        send("POST", "radio/play", buildJsonObject { put("station", favId); put("force", force) })
    /** `POST /radio/play`: a station as listed (search results, recent). */
    suspend fun radioPlay(s: RadioStation, force: Boolean = false): PlayerStatus =
        send("POST", "radio/play", buildJsonObject { put("item", stationJson(s)); put("force", force) })
    /** `POST /radio/play`: a stream address, shown as [name]. */
    suspend fun radioPlayUrl(url: String, name: String? = null, force: Boolean = false): PlayerStatus =
        send("POST", "radio/play", buildJsonObject { put("url", url); name?.let { put("name", it) }; put("force", force) })
    /** `POST /radio/play`: the next (1) or previous (−1) favourite. */
    suspend fun radioStep(step: Int, force: Boolean = false): PlayerStatus =
        send("POST", "radio/play", buildJsonObject { put("step", step); put("force", force) })
    /** `POST /radio/stop`. */
    suspend fun radioStop(): PlayerStatus = send("POST", "radio/stop")

    // ---- recordings ----
    /** `GET /recordings`: planned, running and finished recordings, and the disk space. */
    suspend fun recordings(): RecordingList = get("recordings")
    /** `POST /recordings`: channel [channel] from [start] to [stop] (Unix seconds; a start in the past: from now). */
    suspend fun record(channel: Long, start: Long, stop: Long, title: String?, desc: String?): Recording =
        send("POST", "recordings", buildJsonObject {
            put("channel", channel)
            put("start", start)
            put("stop", stop)
            title?.let { put("title", it) }
            desc?.let { put("desc", it) }
        })
    /** `POST /recordings/{id}/stop`: end a running recording (kept) or cancel a planned one. */
    suspend fun stopRecording(id: Long) { call("POST", url("recordings/$id/stop")) }
    /** `DELETE /recordings/{id}`: the recording and its file; 409 `recording` while it runs (stop it first). */
    suspend fun deleteRecording(id: Long) { call("DELETE", url("recordings/$id")) }
    /** `POST /recordings/{id}/play`, from where it was left ([resume]) or from the start. */
    suspend fun playRecording(id: Long, resume: Boolean = true, force: Boolean = false): PlayerStatus =
        send("POST", "recordings/$id/play", buildJsonObject {
            put("resume", resume)
            put("force", force)
        })

    // ---- devices ----
    /** `GET /devices`: the paired devices. */
    suspend fun devices(): List<Device> = get<DeviceList>("devices").devices
    /** `DELETE /devices/{id}`: unpair a device (another one: admin only); its token stops working at once. */
    suspend fun revoke(id: Long) { call("DELETE", url("devices/$id")) }
    /** `GET /devices/me`: this device as the player knows it (its role may have changed). */
    suspend fun me(): Device = get("devices/me")
    /** `PUT /devices/{id}`: [role] admin or control. Admin; 409 `last_admin` for the last admin giving up its role. */
    suspend fun setRole(id: Long, role: String) { call("PUT", url("devices/$id"), buildJsonObject { put("role", role) }) }

    companion object {
        /**
         * `POST /pair` (no token): pair with the player whose certificate has
         * [fingerprint] (from the QR code, or, on manual entry, from
         * [probeFingerprint] after the user compared it with what `prmpctl
         * pair` shows), giving the pairing [code] and this [deviceName].
         * Answers the new device token, to be stored (see
         * [io.github.hofheinz.prmp.data.ServerStore]). Errors as for the
         * class: 403 `wrong_code`, `no_pairing` or `pairing_locked`, 429
         * `rate_limited`; a different certificate fails the handshake
         * (IOException).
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

        /**
         * Connects without a token, trusting any certificate, only to learn
         * its fingerprint (lower-case hex) for the user to compare. Nothing
         * is sent but `GET /status`. Throws if no certificate was seen.
         */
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

/**
 * Runs this call on [Dispatchers.IO] and answers its text ([bodyOrThrow]).
 * The coroutine can be cancelled any time without waiting for the network
 * (a time limit then holds); the request itself is then dropped if [giveUp],
 * else runs to its end unheard.
 */
internal suspend fun Call.text(giveUp: Boolean): String = suspendCancellableCoroutine { cont ->
    if (giveUp) cont.invokeOnCancellation { cancel() }
    // Not `enqueue`: OkHttp runs only five of those at a time per player.
    Dispatchers.IO.asExecutor().execute { cont.resumeWith(runCatching { execute().use { it.bodyOrThrow() } }) }
}

/** The answer's text if successful, else [ApiException] from the player's error body. */
internal fun Response.bodyOrThrow(): String {
    val text = body.string()
    if (isSuccessful) return text
    val err = runCatching { ApiJson.decodeFromString(ApiErrorBody.serializer(), text) }.getOrNull()
    throw ApiException(code, err?.error ?: "http_$code", err?.message?.takeIf { it.isNotEmpty() } ?: message)
}

/**
 * Sockets without Nagle's algorithm: a small message (a pointer move) is
 * sent at once instead of waiting for the answer to the one before.
 */
private object NoDelaySockets : javax.net.SocketFactory() {
    private val plain = javax.net.SocketFactory.getDefault()
    private fun java.net.Socket.fast() = apply { tcpNoDelay = true }
    override fun createSocket(): java.net.Socket = plain.createSocket().fast()
    override fun createSocket(host: String, port: Int): java.net.Socket = plain.createSocket(host, port).fast()
    override fun createSocket(host: String, port: Int, local: java.net.InetAddress, localPort: Int): java.net.Socket =
        plain.createSocket(host, port, local, localPort).fast()
    override fun createSocket(host: java.net.InetAddress, port: Int): java.net.Socket = plain.createSocket(host, port).fast()
    override fun createSocket(host: java.net.InetAddress, port: Int, local: java.net.InetAddress, localPort: Int): java.net.Socket =
        plain.createSocket(host, port, local, localPort).fast()
}
