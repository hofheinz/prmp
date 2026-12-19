package io.github.hofheinz.prmp.api

import io.github.hofheinz.prmp.data.ServerConfig
import kotlinx.coroutines.Dispatchers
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
private val M3U_TYPE = "audio/x-mpegurl; charset=utf-8".toMediaType()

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

    /**
     * The touchpad's stream to the page (web/pad): inputs as JSON texts as
     * they come, answers ({"field": …}, {"error": …}) back. On sockets that
     * send each small message at once.
     */
    fun webPad(listener: okhttp3.WebSocketListener): okhttp3.WebSocket =
        padHttp.newWebSocket(Request.Builder().url(url("web/pad")).build(), listener)

    private val padHttp: OkHttpClient by lazy { http.newBuilder().socketFactory(NoDelaySockets).build() }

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
            (if (slow) slowHttp else http).newCall(req.build()).execute().use { it.bodyOrThrow() }
        }

    /** For requests that make the player download (several sites, one after the other). */
    private val slowHttp: OkHttpClient by lazy { http.newBuilder().readTimeout(150, TimeUnit.SECONDS).build() }

    private suspend inline fun <reified T> get(path: String, vararg query: Pair<String, Any?>): T =
        ApiJson.decodeFromString(serializer<T>(), call("GET", url(path, *query)))

    private suspend inline fun <reified T> send(method: String, path: String, body: JsonObject? = null, version: Long? = null): T =
        ApiJson.decodeFromString(serializer<T>(), call(method, url(path), body, version))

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

    suspend fun setOptions(
        shuffle: Boolean? = null,
        repeat: RepeatMode? = null,
        replaygain: String? = null,
        layout: String? = null,
        upmix: String? = null,
        tvStandby: String? = null,
        tvOn: String? = null,
        upmixParams: Map<String, Float>? = null,
        subtitles: String? = null,
        videoMode: String? = null,
        blackBars: String? = null,
        /** Key → action; "default" gives a key its own function back. */
        remoteKeys: Map<String, String>? = null,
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
            subtitles?.let { put("subtitles", it) }
            videoMode?.let { put("video_mode", it) }
            blackBars?.let { put("black_bars", it) }
            remoteKeys?.let { m -> put("remote_keys", buildJsonObject { m.forEach { (k, v) -> put(k, v) } }) }
        })

    /** The TV's display modes (capability `video_mode`). */
    suspend fun videoModes(): VideoModes = get("video/modes")

    suspend fun upmixInfo(): UpmixInfo = get("player/upmix")

    /** Pink noise on one speaker (fl, fr, c, lfe, sl, sr) or each in turn (all). */
    suspend fun speakerTest(channel: String, force: Boolean = false): PlayerStatus =
        send("POST", "player/speaker-test", buildJsonObject { put("channel", channel); put("force", force) })

    /** [target]: "player" (its own volume), "tv" (by CEC), or null: as the player is set up. */
    suspend fun volume(cmd: String, target: String? = null) {
        call("POST", if (target == null) url("volume/$cmd") else url("volume/$cmd", "target" to target))
    }

    // ---- videos ----
    suspend fun videos(sort: String = "title"): VideoList = get("videos", "sort" to sort)
    suspend fun video(id: Long): VideoInfo = get("videos/$id")
    fun posterUrl(id: Long, size: Int = 256): String = url("videos/$id/poster", "size" to size).toString()

    /** Play a video, from where it was left ([resume]) or from the start; [title] picks a disc title. */
    suspend fun playVideo(id: Long, resume: Boolean = true, title: Long? = null, force: Boolean = false): PlayerStatus =
        send("POST", "videos/$id/play", buildJsonObject {
            put("resume", resume)
            title?.let { put("title", it) }
            put("force", force)
        })

    /** Forget the resume position and the watched mark. */
    /** Forget where playback stopped and what was watched (of one disc [title], or all). */
    suspend fun resetVideo(id: Long, title: Long? = null) {
        call("DELETE", if (title == null) url("videos/$id/state") else url("videos/$id/state", "title" to title))
    }

    /** The titles of a disc; for a Blu-ray the player may need a few seconds. */
    suspend fun videoTitles(id: Long): DiscTitles = get("videos/$id/titles")

    /** Number of the first episode on a disc of a series; null: count again. */
    suspend fun setFirstEpisode(id: Long, first: Int?): DiscTitles =
        send("PUT", "videos/$id/episodes", buildJsonObject { put("first", first?.let(::JsonPrimitive) ?: JsonNull) })

    /** Episode number of one title of a series disc; 0: not an episode; null: counted. [season]: another season than the disc's. */
    suspend fun setTitleEpisode(id: Long, title: Long, episode: Int?, season: Int? = null, count: Int = 1): DiscTitles =
        send("PUT", "videos/$id/titles/$title/episode", buildJsonObject {
            put("episode", episode?.let(::JsonPrimitive) ?: JsonNull)
            if (season != null) put("season", season)
            if (count > 1) put("count", count)
        })

    /** Name a disc title; null or blank: the name from the episode guide (capability `title_names`). */
    suspend fun setTitleName(id: Long, title: Long, name: String?): DiscTitles =
        send("PUT", "videos/$id/titles/$title/name", buildJsonObject { put("name", name?.let(::JsonPrimitive) ?: JsonNull) })

    /** Write the metadata files (.prmp.toml) of all videos into the player's metadata folder. */
    suspend fun exportVideoMetadata(): MetadataExport = send("POST", "videos/export_metadata", buildJsonObject { })

    suspend fun setMainTitle(id: Long, title: Long?): DiscTitles =
        send("PUT", "videos/$id/main_title", buildJsonObject { put("title", title?.let(::JsonPrimitive) ?: JsonNull) })

    /** Films and series in Wikidata by title; the player makes the request. */
    suspend fun searchVideoDetails(query: String, lang: String): List<VideoHit> =
        get<VideoHits>("videos/lookup/search", "q" to query, "lang" to lang).hits

    /**
     * Have the player look the video up (by [imdb], else its own IMDb ID)
     * and store details, poster and a series' episodes.
     */
    suspend fun lookupVideo(id: Long, imdb: String?, lang: String): VideoLookup =
        ApiJson.decodeFromString(
            VideoLookup.serializer(),
            call("POST", url("videos/$id/lookup"), buildJsonObject { imdb?.let { put("imdb", it) }; put("lang", lang) }, slow = true),
        )

    /** Start the player's job that fetches all missing details (or join a running one). */
    suspend fun lookupMissing(lang: String): VideoFill = send("POST", "videos/lookup_missing", buildJsonObject { put("lang", lang) })
    suspend fun lookupMissingState(): VideoFill = get("videos/lookup_missing")
    suspend fun cancelLookupMissing(): VideoFill = send("DELETE", "videos/lookup_missing")

    suspend fun putVideoDetails(id: Long, d: VideoDetails) {
        call("PUT", url("videos/$id/details"), ApiJson.encodeToJsonElement(VideoDetails.serializer(), d.copy(fetched = null)) as JsonObject)
    }

    suspend fun deleteVideoDetails(id: Long) {
        call("DELETE", url("videos/$id/details"))
    }

    suspend fun putPoster(id: Long, image: ByteArray, mime: String) {
        call("PUT", url("videos/$id/poster"), raw = image.toRequestBody(mime.toMediaType()))
    }

    suspend fun rescanVideos() {
        call("POST", url("videos/rescan"))
    }

    /** Audio/subtitle track (id, "no" or "auto"), chapter or disc title of the playing video. */
    suspend fun lights(): LightsInfo = get("lights")

    suspend fun putLights(enabled: Boolean, room: Long?, s: LightsSettings): LightsInfo {
        val body = ApiJson.encodeToJsonElement(LightsSettings.serializer(), s) as JsonObject
        return send("PUT", "lights", JsonObject(body + mapOf("enabled" to JsonPrimitive(enabled), "room" to (room?.let(::JsonPrimitive) ?: JsonNull))))
    }

    suspend fun identifyLights(names: List<String>) {
        call("POST", url("lights/identify"), buildJsonObject { put("lights", JsonArray(names.map(::JsonPrimitive))) })
    }

    suspend fun lightsDiagnostics(): LightsDiagnostics = get("lights/diagnostics")

    suspend fun resetLightsDiagnostics(): LightsDiagnostics = send("POST", "lights/diagnostics/reset", buildJsonObject { })

    /** Debug mode: Zigbee problems arrive as `lights_problem` events (ends by itself after 30 minutes). */
    suspend fun lightsDebug(on: Boolean): LightsDiagnostics = send("POST", "lights/debug", buildJsonObject { put("on", on) })

    /** [kind]: sync, rate or stop. */
    suspend fun lightsTest(kind: String, force: Boolean = false): LightsDiagnostics =
        send("POST", "lights/test", buildJsonObject { put("kind", kind); put("force", force) })

    /** Let new devices join for [seconds] (0 stops). */
    suspend fun permitJoin(seconds: Int): LightsInfo = send("POST", "lights/permit-join", buildJsonObject { put("seconds", seconds) })

    /** Switch, dim or colour a light or group by name. */
    suspend fun controlLight(target: String, on: Boolean? = null, brightness: Int? = null, hex: String? = null, colorTemp: Int? = null) {
        call("POST", url("lights/control"), buildJsonObject {
            put("target", target)
            on?.let { put("state", if (it) "ON" else "OFF") }
            brightness?.let { put("brightness", it.coerceIn(0, 254)) }
            hex?.let { put("color", buildJsonObject { put("hex", it) }) }
            colorTemp?.let { put("color_temp", it) }
        })
    }

    suspend fun renameLightDevice(ieee: String, name: String): LightsInfo =
        send("PUT", "lights/devices/$ieee", buildJsonObject { put("name", name) })

    /** Into a room (group ID), or out of all rooms (null). */
    suspend fun setLightDeviceRoom(ieee: String, room: Long?): LightsInfo =
        send("PUT", "lights/devices/$ieee", buildJsonObject { put("room", room?.let(::JsonPrimitive) ?: JsonNull) })

    suspend fun removeLightDevice(ieee: String, force: Boolean): LightsInfo =
        ApiJson.decodeFromString(LightsInfo.serializer(), call("DELETE", url("lights/devices/$ieee", "force" to force)))

    suspend fun bindRemote(ieee: String) {
        call("POST", url("lights/devices/$ieee/bind"))
    }

    suspend fun createLightGroup(name: String, room: Boolean, members: List<String>? = null): LightsInfo =
        send("POST", "lights/groups", buildJsonObject {
            put("name", name)
            put("room", room)
            members?.let { put("members", JsonArray(it.map(::JsonPrimitive))) }
        })

    /** [members]: IEEE addresses. */
    suspend fun updateLightGroup(id: Long, name: String? = null, members: List<String>? = null, room: Boolean? = null): LightsInfo =
        send("PUT", "lights/groups/$id", buildJsonObject {
            name?.let { put("name", it) }
            members?.let { put("members", JsonArray(it.map(::JsonPrimitive))) }
            room?.let { put("room", it) }
        })

    suspend fun deleteLightGroup(id: Long): LightsInfo = send("DELETE", "lights/groups/$id")

    suspend fun saveScene(group: Long, name: String): LightsInfo =
        send("POST", "lights/groups/$group/scenes", buildJsonObject { put("name", name) })

    suspend fun updateScene(group: Long, scene: Long, name: String? = null, capture: Boolean = false): LightsInfo =
        send("PUT", "lights/groups/$group/scenes/$scene", buildJsonObject {
            name?.let { put("name", it) }
            put("capture", capture)
        })

    suspend fun deleteScene(group: Long, scene: Long): LightsInfo = send("DELETE", "lights/groups/$group/scenes/$scene")

    suspend fun recallScene(group: Long, scene: Long) {
        call("POST", url("lights/groups/$group/scenes/$scene/recall"))
    }

    /** The next scene of a group ([step] 1) or the one before (−1), as a remote's arrows do. */
    suspend fun nextScene(group: Long, step: Int = 1): LightsInfo =
        send("POST", "lights/groups/$group/next-scene", buildJsonObject { put("step", step) })

    /** Start or change a room's atmosphere; unset values come from the palette. */
    suspend fun startAtmosphere(group: Long, palette: String, speed: Float? = null, brightness: Int? = null, depth: Float? = null): LightsInfo =
        send("POST", "lights/groups/$group/atmosphere", buildJsonObject {
            put("palette", palette)
            speed?.let { put("speed", it.coerceIn(0f, 1f)) }
            brightness?.let { put("brightness", it.coerceIn(1, 254)) }
            depth?.let { put("depth", it.coerceIn(0f, 1f)) }
        })

    suspend fun stopAtmosphere(group: Long): LightsInfo = send("DELETE", "lights/groups/$group/atmosphere")

    private fun paletteBody(name: String?, colors: List<String>?, speed: Float?, brightness: Int?, depth: Float?) = buildJsonObject {
        name?.let { put("name", it) }
        colors?.let { put("colors", JsonArray(it.map(::JsonPrimitive))) }
        speed?.let { put("speed", it.coerceIn(0f, 1f)) }
        brightness?.let { put("brightness", it.coerceIn(1, 254)) }
        depth?.let { put("depth", it.coerceIn(0f, 1f)) }
    }

    suspend fun createPalette(name: String, colors: List<String>, speed: Float, brightness: Int, depth: Float): LightsInfo =
        send("POST", "lights/palettes", paletteBody(name, colors, speed, brightness, depth))

    suspend fun updatePalette(id: String, name: String? = null, colors: List<String>? = null, speed: Float? = null, brightness: Int? = null, depth: Float? = null): LightsInfo =
        send("PUT", "lights/palettes/$id", paletteBody(name, colors, speed, brightness, depth))

    suspend fun deletePalette(id: String): LightsInfo = send("DELETE", "lights/palettes/$id")

    /** Bring back the palettes prmp comes with ([id]: only that one): deleted ones return, changed ones are reset. */
    suspend fun restorePalettes(id: String? = null): LightsInfo =
        send("POST", if (id == null) "lights/palettes/restore" else "lights/palettes/$id/restore")

    /** The palettes a room offers as shortcuts on the rooms overview, in order. */
    suspend fun setAtmosphereShortcuts(group: Long, palettes: List<String>): LightsInfo =
        send("PUT", "lights/groups/$group/shortcuts", buildJsonObject { put("palettes", JsonArray(palettes.map(::JsonPrimitive))) })

    /** [picture] false switches the picture off, the sound playing on (capability `video_picture`). */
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

    // ---- pictures of artists ----
    /** The artist's picture ([fanart]: its backdrop); [version] changes with it. */
    fun artistImageUrl(name: String, size: Int, version: Long, fanart: Boolean = false): String =
        url("library/artists/image", "name" to name, "size" to size, "fanart" to if (fanart) true else null, "v" to version).toString()
    suspend fun artist(name: String): ArtistInfo = get("library/artist", "name" to name)
    /** The player downloads a picture ([mbid], [file]: picked from [artistCandidates]). */
    suspend fun lookupArtistImage(name: String, mbid: String? = null, file: String? = null): ArtistLookup =
        ApiJson.decodeFromString(
            ArtistLookup.serializer(),
            call(
                "POST", url("library/artists/image/lookup"),
                buildJsonObject { put("name", name); mbid?.let { put("mbid", it) }; file?.let { put("file", it) } },
                slow = true,
            ),
        )
    suspend fun artistCandidates(name: String, mbid: String? = null): List<ArtistCandidate> =
        ApiJson.decodeFromString(
            ArtistCandidates.serializer(),
            call("GET", url("library/artists/image/candidates", "name" to name, "mbid" to mbid), slow = true),
        ).candidates
    fun artistPreviewUrl(file: String): String = url("library/artists/image/preview", "file" to file).toString()
    suspend fun removeArtistImage(name: String) { call("DELETE", url("library/artists/image", "name" to name)) }
    suspend fun artistImagesMissing(): ArtistFill = send("POST", "library/artists/images_missing")
    suspend fun artistImagesMissingState(): ArtistFill = get("library/artists/images_missing")
    suspend fun cancelArtistImagesMissing(): ArtistFill = send("DELETE", "library/artists/images_missing")
    suspend fun search(q: String, limit: Int = 50): SearchResult = get("library/search", "q" to q, "limit" to limit)
    suspend fun rescan() { call("POST", url("library/rescan")) }
    suspend fun track(id: Long): TrackDetail = get("library/tracks/$id")
    suspend fun byMbid(mbid: String): MbidMatches = get("library/mbid/$mbid")

    /** The compact library catalogue (raw JSON); just the version if [have] is still current. */
    suspend fun catalog(have: String? = null): String = call("GET", url("library/catalog", "version" to have))
    suspend fun lyrics(trackId: Long): PlayerLyrics = get("library/tracks/$trackId/lyrics")
    suspend fun putLyrics(trackId: Long, l: io.github.hofheinz.prmp.data.LyricsData) {
        send<JsonObject>("PUT", "library/tracks/$trackId/lyrics", buildJsonObject {
            put("text", l.text?.let(::JsonPrimitive) ?: JsonNull)
            put("synced", l.synced)
            put("instrumental", l.instrumental)
            put("source", l.source)
        })
    }
    suspend fun deleteLyrics(trackId: Long) { call("DELETE", url("library/tracks/$trackId/lyrics")) }
    suspend fun clearLyrics() { call("DELETE", url("lyrics")) }

    // ---- playlists ----
    suspend fun playlists(): List<PlaylistSummary> = get<PlaylistList>("playlists").playlists
    suspend fun playlist(id: Long): PlaylistDetail = get("playlists/$id")

    private fun JsonObjectBuilder.source(tracks: List<Long>, album: String?, fromQueue: Boolean) {
        putJsonArray("tracks") { tracks.forEach { add(JsonPrimitive(it)) } }
        album?.let { put("album", it) }
        if (fromQueue) put("from_queue", true)
    }

    suspend fun createPlaylist(name: String, tracks: List<Long> = emptyList(), album: String? = null, fromQueue: Boolean = false): PlaylistSummary =
        send("POST", "playlists", buildJsonObject { put("name", name); source(tracks, album, fromQueue) })
    suspend fun renamePlaylist(id: Long, name: String): PlaylistSummary =
        send("PUT", "playlists/$id", buildJsonObject { put("name", name) })
    suspend fun deletePlaylist(id: Long) { call("DELETE", url("playlists/$id")) }
    suspend fun playlistAdd(
        id: Long,
        tracks: List<Long> = emptyList(),
        album: String? = null,
        fromQueue: Boolean = false,
        position: Int? = null,
        version: Long? = null,
    ): PlaylistSummary =
        send("POST", "playlists/$id/entries", buildJsonObject { source(tracks, album, fromQueue); position?.let { put("position", it) } }, version)
    suspend fun playlistReplace(id: Long, tracks: List<Long> = emptyList(), fromQueue: Boolean = false, version: Long? = null): PlaylistSummary =
        send("PUT", "playlists/$id/entries", buildJsonObject { source(tracks, null, fromQueue) }, version)
    suspend fun playlistRemove(id: Long, index: Int, version: Long? = null): PlaylistSummary =
        ApiJson.decodeFromString(PlaylistSummary.serializer(), call("DELETE", url("playlists/$id/entries/$index"), version = version))
    suspend fun playlistMove(id: Long, from: Int, to: Int, version: Long? = null): PlaylistSummary =
        send("POST", "playlists/$id/move", buildJsonObject { put("from", from); put("to", to) }, version)
    suspend fun playlistQueue(id: Long, mode: AddMode, play: Boolean = false, force: Boolean = false): PlaylistQueueResult =
        send("POST", "playlists/$id/queue", buildJsonObject { put("mode", mode.wire); put("play", play); put("force", force) })
    suspend fun exportPlaylist(id: Long): String = call("GET", url("playlists/$id/m3u8"))
    suspend fun importPlaylist(text: String, name: String?): ImportResult =
        ApiJson.decodeFromString(
            ImportResult.serializer(),
            call("POST", url("playlists/import", "name" to name), raw = text.toRequestBody(M3U_TYPE)),
        )

    // ---- favourites ----
    suspend fun favorites(): Favorites = get("favorites")
    /** [id]: track ID, album ID or artist name. */
    suspend fun setFavorite(kind: FavKind, id: String) { call("PUT", favUrl(kind, id)) }
    /** [id]: a favourite key or a library ID. */
    suspend fun removeFavorite(kind: FavKind, id: String) { call("DELETE", favUrl(kind, id)) }

    /** Keys and names may contain slashes: one encoded path segment. */
    private fun favUrl(kind: FavKind, id: String): HttpUrl =
        base.newBuilder().addPathSegment("favorites").addPathSegment(kind.wire).addPathSegment(id).build()

    // ---- metadata folder ----
    /** A MusicBrainz page fetched before by some device; null: not yet. */
    suspend fun mbPage(kind: String, id: String): String? = try {
        call("GET", url("metadata/musicbrainz/$kind/$id"))
    } catch (e: ApiException) {
        if (e.status == 404) null else throw e
    }
    suspend fun putMbPage(kind: String, id: String, json: String) {
        call("PUT", url("metadata/musicbrainz/$kind/$id"), raw = json.toRequestBody(JSON_TYPE))
    }
    /** Tracks nobody has looked up lyrics for yet. */
    suspend fun lyricsMissing(): List<Track> = get<TrackList>("lyrics/missing").tracks

    // ---- live TV ----
    suspend fun channels(): ChannelList = get("tv/channels")
    /** Take a playlist's channels: added to the list ([add]: those not in it yet), or as the list. */
    suspend fun importChannels(m3u: String, add: Boolean): ChannelImport =
        ApiJson.decodeFromString(
            ChannelImport.serializer(),
            call("POST", url("tv/channels/import", "mode" to if (add) "add" else "replace"), raw = m3u.toRequestBody(M3U_TYPE)),
        )
    suspend fun setChannelHidden(id: Long, hidden: Boolean) {
        call("PUT", url("tv/channels/$id"), buildJsonObject { put("hidden", hidden) })
    }
    /** Add one channel at list place [index] (none: at the end). */
    suspend fun addChannel(e: ChannelEdit, index: Int? = null): Channel =
        send<ChannelAdded>("POST", "tv/channels", buildJsonObject {
            put("name", e.name); put("url", e.url)
            e.group.takeIf { it.isNotBlank() }?.let { put("group", it) }
            e.epgId.takeIf { it.isNotBlank() }?.let { put("epg_id", it) }
            e.logo.takeIf { it.isNotBlank() }?.let { put("logo", it) }
            index?.let { put("index", it) }
        }).channel
    /** Change a channel (empty group, guide id or logo: removed). */
    suspend fun editChannel(id: Long, e: ChannelEdit) {
        call("PUT", url("tv/channels/$id"), buildJsonObject {
            put("name", e.name); put("url", e.url); put("group", e.group); put("epg_id", e.epgId); put("logo", e.logo)
        })
    }
    suspend fun removeChannel(id: Long) { call("DELETE", url("tv/channels/$id")) }
    /** Move a channel to [to] (its index in the list without it). */
    suspend fun moveChannel(id: Long, to: Int) {
        call("POST", url("tv/channels/$id/move"), buildJsonObject { put("to", to) })
    }
    /** The guide's channels, to pair a channel with one by hand. */
    suspend fun guideChannels(): GuideChannels = get("tv/guide/channels")

    /** Programmes of channel [id] between [from] and [to] (unix seconds; default: 3 h ago to 8 days ahead). */
    suspend fun guide(id: Long, from: Long? = null, to: Long? = null): ChannelGuide =
        get("tv/guide", "channel" to id, "from" to from, "to" to to)
    /** [json]: `{"source":…,"channels":{"<channel id>":[programme…]}}`. */
    suspend fun putGuide(json: ByteArray): GuideStats =
        ApiJson.decodeFromString(GuideStats.serializer(), call("PUT", url("tv/guide"), raw = json.toRequestBody(JSON_TYPE)))
    suspend fun deleteGuide() { call("DELETE", url("tv/guide")) }

    /** Where the player fetches its guide (0.6.14, capability `tv_guide_source`). */
    suspend fun guideSource(): GuideSource = get("tv/guide/source")
    /** Admin: change what is given ([url] "" removes the address). */
    suspend fun setGuideSource(url: String? = null, auto: Boolean? = null, everyHours: Int? = null): GuideSource =
        send("PUT", "tv/guide/source", buildJsonObject {
            url?.let { put("url", it) }
            auto?.let { put("auto", it) }
            everyHours?.let { put("every_hours", it) }
        })
    /** Admin: the player fetches its guide now, in the background (`tv_guide` events). */
    suspend fun updateGuide(): GuideSource = send("POST", "tv/guide/update")

    /** Play channel [id], or the channel [number], or one [step] up/down; none: the last one. */
    suspend fun tvPlay(id: Long? = null, number: Int? = null, step: Int? = null, force: Boolean = false): PlayerStatus =
        send("POST", "tv/play", buildJsonObject {
            id?.let { put("channel", it) }
            number?.let { put("number", it) }
            step?.let { put("step", it) }
            put("force", force)
        })

    // ---- online videos ----
    /** Search videos, or ([kind] "playlist") online playlists. */
    suspend fun onlineSearch(q: String, kind: String = "video", limit: Int? = null): OnlineSearch =
        get("online/search", "q" to q, "kind" to kind, "limit" to limit)
    suspend fun onlineResolve(url: String): OnlineResolved =
        ApiJson.decodeFromString(OnlineResolved.serializer(), call("GET", url("online/resolve", "url" to url), slow = true))

    private fun JsonObjectBuilder.items(name: String, items: List<OnlineItem>) {
        put(name, ApiJson.encodeToJsonElement(kotlinx.serialization.builtins.ListSerializer(OnlineItem.serializer()), items.map(::sendable)))
    }

    /** Only what the player keeps (not favourite ids, resume positions, …). */
    private fun sendable(i: OnlineItem) = i.copy(resumeMs = null, favId = null, played = null)

    /** Play [item] (an online playlist: all its videos). */
    suspend fun onlinePlay(item: OnlineItem, resume: Boolean = true, force: Boolean = false): PlayerStatus =
        send("POST", "online/play", buildJsonObject {
            put("item", ApiJson.encodeToJsonElement(OnlineItem.serializer(), sendable(item)))
            put("resume", resume)
            put("force", force)
        })
    /** Play an address the player looks up first (a video, or a playlist's videos). */
    suspend fun onlinePlayUrl(url: String, force: Boolean = false): PlayerStatus =
        send("POST", "online/play", buildJsonObject { put("url", url); put("force", force) })
    /** Play [entries] from [index], as a list called [name]. */
    suspend fun onlinePlayList(entries: List<OnlineItem>, index: Int, name: String?, resume: Boolean = true, force: Boolean = false): PlayerStatus =
        send("POST", "online/play", buildJsonObject {
            items("entries", entries)
            put("index", index)
            name?.let { put("name", it) }
            put("resume", resume)
            put("force", force)
        })
    /** Play one of the player's online playlists from [index]. */
    suspend fun onlinePlayPlaylist(id: Long, index: Int = 0, resume: Boolean = true, force: Boolean = false): PlayerStatus =
        send("POST", "online/play", buildJsonObject { put("playlist", id); put("index", index); put("resume", resume); put("force", force) })

    suspend fun onlineFavorites(): List<OnlineItem> = get<OnlineFavorites>("online/favorites").favorites
    suspend fun addOnlineFavorite(item: OnlineItem): OnlineItem =
        ApiJson.decodeFromString(
            OnlineItem.serializer(),
            call("POST", url("online/favorites"), ApiJson.encodeToJsonElement(OnlineItem.serializer(), sendable(item)) as JsonObject),
        )
    suspend fun removeOnlineFavorite(favId: Long) { call("DELETE", url("online/favorites/$favId")) }

    suspend fun onlinePlaylists(): List<OnlinePlaylistInfo> = get<OnlinePlaylists>("online/playlists").playlists
    suspend fun onlinePlaylist(id: Long): OnlinePlaylistDetail = get("online/playlists/$id")
    suspend fun createOnlinePlaylist(name: String, entries: List<OnlineItem> = emptyList()): OnlinePlaylistInfo =
        send("POST", "online/playlists", buildJsonObject { put("name", name); items("entries", entries) })
    /** Keep the online playlist at [source] as one of ours (named [name], else as it is online). */
    suspend fun saveOnlinePlaylist(source: String, name: String? = null): OnlinePlaylistInfo =
        ApiJson.decodeFromString(
            OnlinePlaylistInfo.serializer(),
            call("POST", url("online/playlists"), buildJsonObject { put("source", source); name?.let { put("name", it) } }, slow = true),
        )
    /** Fetch a playlist kept from an online one anew. */
    suspend fun updateOnlinePlaylist(id: Long): OnlinePlaylistInfo =
        ApiJson.decodeFromString(OnlinePlaylistInfo.serializer(), call("POST", url("online/playlists/$id/update"), slow = true))
    suspend fun renameOnlinePlaylist(id: Long, name: String): OnlinePlaylistInfo =
        send("PUT", "online/playlists/$id", buildJsonObject { put("name", name) })
    suspend fun deleteOnlinePlaylist(id: Long) { call("DELETE", url("online/playlists/$id")) }
    suspend fun onlinePlaylistAdd(id: Long, entries: List<OnlineItem>, index: Int? = null, version: Long? = null): OnlinePlaylistInfo =
        send("POST", "online/playlists/$id/entries", buildJsonObject { items("entries", entries); index?.let { put("index", it) } }, version)
    suspend fun onlinePlaylistRemove(id: Long, index: Int, version: Long? = null): OnlinePlaylistInfo =
        ApiJson.decodeFromString(OnlinePlaylistInfo.serializer(), call("DELETE", url("online/playlists/$id/entries/$index"), version = version))
    suspend fun onlinePlaylistMove(id: Long, from: Int, to: Int, version: Long? = null): OnlinePlaylistInfo =
        send("POST", "online/playlists/$id/move", buildJsonObject { put("from", from); put("to", to) }, version)

    suspend fun onlineHistory(): List<OnlineItem> = get<OnlineHistory>("online/history").history
    /** Forget one video of the history, or all of it. */
    suspend fun clearOnlineHistory(url: String? = null) { call("DELETE", url("online/history", "url" to url)) }

    // ---- web pages ----
    suspend fun webBookmarks(): List<WebBookmark> = get<WebBookmarks>("web/bookmarks").bookmarks

    private fun bookmarkJson(b: WebBookmark) = buildJsonObject {
        put("name", b.name); put("url", b.url); put("fullscreen", b.fullscreen); put("play", b.play); put("start", b.start)
    }

    suspend fun addWebBookmark(b: WebBookmark): WebBookmark = send("POST", "web/bookmarks", bookmarkJson(b))
    suspend fun changeWebBookmark(b: WebBookmark): WebBookmark = send("PUT", "web/bookmarks/${b.id}", bookmarkJson(b))
    suspend fun removeWebBookmark(id: Long) { call("DELETE", url("web/bookmarks/$id")) }
    suspend fun moveWebBookmark(id: Long, to: Int) { call("POST", url("web/bookmarks/$id/move"), buildJsonObject { put("to", to) }) }

    /** Open a bookmark, or an address (neither: the page opened last). */
    suspend fun webOpen(bookmark: Long? = null, address: String? = null, force: Boolean = false): PlayerStatus =
        send("POST", "web/play", buildJsonObject { bookmark?.let { put("bookmark", it) }; address?.let { put("url", it) }; put("force", force) })

    /**
     * One input to the page: text, key, navigate, back or reload (the
     * touchpad's go through [webPad]); move, click, button and scroll too. Answers clicks, keys and text with
     * the kind of text field the focus is in then ("text", "password") or
     * null, so the keyboard can open for it.
     */
    suspend fun webInput(input: JsonObject): String? =
        (ApiJson.parseToJsonElement(call("POST", url("web/input"), input)) as? JsonObject)
            ?.get("field")?.let { it as? JsonPrimitive }?.takeIf { it.isString }?.content

    /**
     * The page's size (the browser's zoom, remembered for the site): "in",
     * "out", "reset" (the default) or "get". Answers the zoom in percent.
     */
    suspend fun webZoom(step: String): Int? =
        (ApiJson.parseToJsonElement(call("POST", url("web/input"), buildJsonObject { put("zoom", step) })) as? JsonObject)
            ?.get("zoom")?.let { it as? JsonPrimitive }?.content?.toIntOrNull()

    /** Watch the video chosen on the page: the player takes it over (full screen, or its stream to mpv). */
    suspend fun webWatch(): PlayerStatus = send("POST", "web/watch")
    suspend fun webText(text: String) = webInput(buildJsonObject { put("text", text) })
    suspend fun webKey(key: String) = webInput(buildJsonObject { put("key", key) })
    suspend fun webNavigate(address: String) = webInput(buildJsonObject { put("navigate", address) })
    suspend fun webBack() = webInput(buildJsonObject { put("back", true) })
    suspend fun webReload() = webInput(buildJsonObject { put("reload", true) })
    suspend fun webFullscreen(on: Boolean) { call("POST", url("web/fullscreen"), buildJsonObject { put("on", on) }) }

    // ---- internet radio ----
    /** Search the station directory (radio-browser.info, through the player). */
    suspend fun radioSearch(q: String, country: String? = null, tag: String? = null, limit: Int? = null): RadioSearch =
        get("radio/search", "q" to q, "country" to country, "tag" to tag, "limit" to limit)

    /** Only what the player keeps of a station (not favourite ids, …). */
    private fun sendable(s: RadioStation) = s.copy(favId = null, hasLogo = false, played = null)
    private fun stationJson(s: RadioStation) = ApiJson.encodeToJsonElement(RadioStation.serializer(), sendable(s)) as JsonObject

    suspend fun radioFavorites(): List<RadioStation> = get<RadioStations>("radio/stations").stations
    /** Add a favourite (a station already there is updated). */
    suspend fun addRadioFavorite(s: RadioStation, index: Int? = null): RadioStation =
        send("POST", "radio/stations", JsonObject(stationJson(s) + listOfNotNull(index?.let { "index" to JsonPrimitive(it) })))
    suspend fun changeRadioFavorite(favId: Long, name: String? = null, url: String? = null): RadioStation =
        send("PUT", "radio/stations/$favId", buildJsonObject { name?.let { put("name", it) }; url?.let { put("url", it) } })
    suspend fun removeRadioFavorite(favId: Long) { call("DELETE", url("radio/stations/$favId")) }
    /** Move a favourite to [to] (its index in the list without it). */
    suspend fun moveRadioFavorite(favId: Long, to: Int): List<RadioStation> =
        send<RadioStations>("POST", "radio/stations/$favId/move", buildJsonObject { put("to", to) }).stations
    /** A favourite's logo, kept by the player. */
    fun radioLogoUrl(favId: Long): String = url("radio/stations/$favId/logo").toString()

    suspend fun radioRecent(): List<RadioStation> = get<RadioRecent>("radio/recent").recent
    /** Forget one station of the recent list, or all of them. */
    suspend fun clearRadioRecent(url: String? = null) { call("DELETE", url("radio/recent", "url" to url)) }

    /** Play a favourite. */
    suspend fun radioPlayFavorite(favId: Long, force: Boolean = false): PlayerStatus =
        send("POST", "radio/play", buildJsonObject { put("station", favId); put("force", force) })
    /** Play a station as listed (search results, recent). */
    suspend fun radioPlay(s: RadioStation, force: Boolean = false): PlayerStatus =
        send("POST", "radio/play", buildJsonObject { put("item", stationJson(s)); put("force", force) })
    /** Play a stream address. */
    suspend fun radioPlayUrl(url: String, name: String? = null, force: Boolean = false): PlayerStatus =
        send("POST", "radio/play", buildJsonObject { put("url", url); name?.let { put("name", it) }; put("force", force) })
    /** The next (1) or previous (-1) favourite. */
    suspend fun radioStep(step: Int, force: Boolean = false): PlayerStatus =
        send("POST", "radio/play", buildJsonObject { put("step", step); put("force", force) })
    suspend fun radioStop(): PlayerStatus = send("POST", "radio/stop")

    // ---- recordings ----
    suspend fun recordings(): RecordingList = get("recordings")
    /** Record channel [channel] from [start] to [stop] (a start in the past: from now). */
    suspend fun record(channel: Long, start: Long, stop: Long, title: String?, desc: String?): Recording =
        send("POST", "recordings", buildJsonObject {
            put("channel", channel)
            put("start", start)
            put("stop", stop)
            title?.let { put("title", it) }
            desc?.let { put("desc", it) }
        })
    /** End a running recording (kept) or cancel a planned one. */
    suspend fun stopRecording(id: Long) { call("POST", url("recordings/$id/stop")) }
    suspend fun deleteRecording(id: Long) { call("DELETE", url("recordings/$id")) }
    suspend fun playRecording(id: Long, resume: Boolean = true, force: Boolean = false): PlayerStatus =
        send("POST", "recordings/$id/play", buildJsonObject {
            put("resume", resume)
            put("force", force)
        })

    // ---- devices ----
    suspend fun devices(): List<Device> = get<DeviceList>("devices").devices
    suspend fun revoke(id: Long) { call("DELETE", url("devices/$id")) }
    suspend fun me(): Device = get("devices/me")
    suspend fun setRole(id: Long, role: String) { call("PUT", url("devices/$id"), buildJsonObject { put("role", role) }) }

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
