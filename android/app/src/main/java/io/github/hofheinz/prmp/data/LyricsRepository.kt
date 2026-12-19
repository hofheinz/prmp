package io.github.hofheinz.prmp.data

import android.content.Context
import io.github.hofheinz.prmp.api.Track
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.File

/** Why there are no lyrics to show. */
enum class LyricsMissing { NOT_FOUND, ONLINE_OFF, OFFLINE_ERROR }

/** The outcome of a lyrics lookup: [Found], or [Missing] and why (with a technical [Missing.detail]). */
sealed interface LyricsResult {
    data class Found(val data: LyricsData) : LyricsResult
    data class Missing(val why: LyricsMissing, val detail: String? = null) : LyricsResult
}

/**
 * Finds lyrics, in this order: the player (lyrics in the music files, or
 * those in its metadata folder, which all devices share) and, only if
 * enabled, lrclib.net. Online results, "none found" included, go to the
 * player, so each track is looked up at most once; this device keeps none.
 */
class LyricsRepository(
    context: Context,
    private val player: PlayerRepository,
    private val lrclib: LrcLib,
    private val onlineEnabled: () -> Boolean,
) {
    init {
        // Before 0.6.0 each device kept its own copy.
        File(context.filesDir, "lyrics").deleteRecursively()
    }

    private val hasPlayerLyrics: Boolean
        get() = player.status.value?.status?.server?.capabilities?.contains("lyrics") == true

    /** [refresh]: ignore an earlier "none found"; look up online again. */
    suspend fun get(t: Track, refresh: Boolean = false): LyricsResult = withContext(Dispatchers.IO) {
        val api = player.api
        // Lyrics the player has: in the files (always first), or fetched before.
        if (api != null && hasPlayerLyrics) {
            val p = runCatching { api.lyrics(t.id) }.getOrNull()
            if (p != null) {
                val local = p.found && p.source != null && !p.cached
                if (local || (!refresh && p.cached)) {
                    val d = LyricsData(p.text, p.synced, p.instrumental, p.source ?: LrcLib.SOURCE)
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
        if (api != null && hasPlayerLyrics) runCatching { api.putLyrics(t.id, d) }
        if (d.text != null || d.instrumental) LyricsResult.Found(d) else LyricsResult.Missing(LyricsMissing.NOT_FOUND)
    }

    /** Forget all fetched lyrics on the player. */
    suspend fun clear() = withContext(Dispatchers.IO) {
        if (hasPlayerLyrics) runCatching { player.api?.clearLyrics() }
    }
}
