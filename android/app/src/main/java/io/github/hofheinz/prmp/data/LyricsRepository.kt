package io.github.hofheinz.prmp.data

import android.content.Context
import io.github.hofheinz.prmp.api.Track
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.io.File
import java.security.MessageDigest

/** Why there are no lyrics to show. */
enum class LyricsMissing { NOT_FOUND, ONLINE_OFF, OFFLINE_ERROR }

sealed interface LyricsResult {
    data class Found(val data: LyricsData) : LyricsResult
    data class Missing(val why: LyricsMissing, val detail: String? = null) : LyricsResult
}

@Serializable
private data class CacheEntry(
    val text: String? = null,
    val synced: Boolean = false,
    val instrumental: Boolean = false,
    val source: String = LrcLib.SOURCE,
    val fetched: Long = 0,
)

/**
 * Finds lyrics, in this order: the device's cache, the player (lyrics in
 * the music files, or the cache all devices share), and, only if enabled,
 * lrclib.net. Online results, "none found" included, are cached on the
 * device and handed to the player, so each track is looked up at most once.
 */
class LyricsRepository(
    context: Context,
    private val player: PlayerRepository,
    private val lrclib: LrcLib,
    private val onlineEnabled: () -> Boolean,
) {
    private val dir = File(context.filesDir, "lyrics")
    private val json = Json { ignoreUnknownKeys = true }

    private fun file(t: Track): File {
        val h = MessageDigest.getInstance("SHA-256").digest(t.favoriteKey.toByteArray())
        return File(dir, h.joinToString("") { "%02x".format(it) }.take(32) + ".json")
    }

    private fun readCache(t: Track): CacheEntry? =
        runCatching { json.decodeFromString(CacheEntry.serializer(), file(t).readText()) }.getOrNull()

    private fun writeCache(t: Track, d: LyricsData) {
        runCatching {
            dir.mkdirs()
            val e = CacheEntry(d.text, d.synced, d.instrumental, d.source, System.currentTimeMillis())
            file(t).writeText(json.encodeToString(CacheEntry.serializer(), e))
        }
    }

    private fun CacheEntry.toResult(): LyricsResult =
        if (text != null || instrumental) {
            LyricsResult.Found(LyricsData(text, synced, instrumental, source))
        } else {
            LyricsResult.Missing(LyricsMissing.NOT_FOUND)
        }

    private val hasPlayerLyrics: Boolean
        get() = player.status.value?.status?.server?.capabilities?.contains("lyrics") == true

    /** [refresh]: ignore earlier "none found" and caches; look up online again. */
    suspend fun get(t: Track, refresh: Boolean = false): LyricsResult = withContext(Dispatchers.IO) {
        if (!refresh) readCache(t)?.let { return@withContext it.toResult() }
        val api = player.api
        // Lyrics the player has: in the files (always first), or cached.
        if (api != null && hasPlayerLyrics) {
            val p = runCatching { api.lyrics(t.id) }.getOrNull()
            if (p != null) {
                val local = p.found && p.source != null && !p.cached
                if (local || (!refresh && p.cached)) {
                    val d = LyricsData(p.text, p.synced, p.instrumental, p.source ?: LrcLib.SOURCE)
                    if (p.cached) writeCache(t, d)
                    return@withContext if (p.found || p.instrumental) LyricsResult.Found(d) else LyricsResult.Missing(LyricsMissing.NOT_FOUND)
                }
            }
        }
        if (!onlineEnabled()) return@withContext LyricsResult.Missing(LyricsMissing.ONLINE_OFF)
        val d = try {
            lrclib.lookup(t.artist, t.title, t.album, t.durationMs)
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            return@withContext LyricsResult.Missing(LyricsMissing.OFFLINE_ERROR, e.message ?: e.toString())
        }
        writeCache(t, d)
        if (api != null && hasPlayerLyrics) runCatching { api.putLyrics(t.id, d) }
        if (d.text != null || d.instrumental) LyricsResult.Found(d) else LyricsResult.Missing(LyricsMissing.NOT_FOUND)
    }

    /** Forget all cached lyrics, on this device and (if [player]) on the player. */
    suspend fun clear(alsoPlayer: Boolean) = withContext(Dispatchers.IO) {
        dir.deleteRecursively()
        if (alsoPlayer && hasPlayerLyrics) runCatching { player.api?.clearLyrics() }
    }

    fun cachedCount(): Int = dir.listFiles()?.size ?: 0
}
