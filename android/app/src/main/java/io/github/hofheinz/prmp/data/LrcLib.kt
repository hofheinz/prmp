package io.github.hofheinz.prmp.data

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.doubleOrNull
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.math.abs

/** Lyrics for one track; [text] is null when none were found. */
data class LyricsData(
    val text: String?,
    val synced: Boolean,
    val instrumental: Boolean,
    /** "lrclib", "file", "tag", … */
    val source: String,
)

/**
 * Client for lrclib.net (free, no API key). Only artist, title, album and
 * duration of the looked-up track are sent.
 */
class LrcLib(private val userAgent: String, private val base: String = "https://lrclib.net/api/") {
    private val http = OkHttpClient.Builder()
        .connectTimeout(15, TimeUnit.SECONDS)
        .callTimeout(30, TimeUnit.SECONDS)
        .build()
    private val json = Json { ignoreUnknownKeys = true }

    suspend fun lookup(artist: String, title: String, album: String, durationMs: Long?): LyricsData = withContext(Dispatchers.IO) {
        val sec = durationMs?.let { (it + 500) / 1000 }
        // Exact match first (LRCLIB allows ±2 s on the duration) …
        val exact = call("get") {
            addQueryParameter("artist_name", artist)
            addQueryParameter("track_name", title)
            if (album.isNotEmpty()) addQueryParameter("album_name", album)
            if (sec != null) addQueryParameter("duration", sec.toString())
        }
        (exact as? JsonObject)?.let { pick(listOf(it), sec) }?.let { return@withContext it }
        // … then a search, accepting only results of about the right length.
        val found = call("search") {
            addQueryParameter("track_name", title)
            addQueryParameter("artist_name", artist)
        }
        val list = (found as? JsonArray)?.mapNotNull { it as? JsonObject }.orEmpty()
        pick(list, sec) ?: LyricsData(null, synced = false, instrumental = false, source = SOURCE)
    }

    private fun call(path: String, params: okhttp3.HttpUrl.Builder.() -> Unit): JsonElement? {
        val url = (base + path).toHttpUrl().newBuilder().apply(params).build()
        val req = Request.Builder().url(url).header("User-Agent", userAgent).build()
        http.newCall(req).execute().use { r ->
            if (r.code == 404) return null
            if (!r.isSuccessful) throw IOException("lrclib.net: HTTP ${r.code}")
            return json.parseToJsonElement(r.body.string())
        }
    }

    companion object {
        const val SOURCE = "lrclib"

        private fun JsonObject.s(k: String) = (this[k] as? JsonPrimitive)?.contentOrNull?.takeIf { it.isNotBlank() }

        /** The best record: right length (±3 s), synced before plain. */
        fun pick(records: List<JsonObject>, durationSec: Long?): LyricsData? {
            val ok = records.filter { r ->
                val d = (r["duration"] as? JsonPrimitive)?.doubleOrNull
                durationSec == null || d == null || abs(d - durationSec) <= 3.0
            }
            val best = ok.firstOrNull { it.s("syncedLyrics") != null }
                ?: ok.firstOrNull { it.s("plainLyrics") != null }
                ?: ok.firstOrNull { (it["instrumental"] as? JsonPrimitive)?.booleanOrNull == true }
                ?: return null
            val synced = best.s("syncedLyrics")
            return LyricsData(
                text = synced ?: best.s("plainLyrics"),
                synced = synced != null,
                instrumental = (best["instrumental"] as? JsonPrimitive)?.booleanOrNull == true,
                source = SOURCE,
            )
        }
    }
}
