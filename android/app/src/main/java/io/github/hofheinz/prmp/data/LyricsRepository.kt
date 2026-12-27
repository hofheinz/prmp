package io.github.hofheinz.prmp.data

import io.github.hofheinz.prmp.api.ApiClient
import io.github.hofheinz.prmp.api.Track
import java.io.IOException
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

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
class LyricsRepository(private val lrclib: LrcLib, private val onlineEnabled: () -> Boolean) {
    /**
     * The lyrics of [t], a track of the player behind [api]. [refresh]:
     * ignore an earlier "none found"; look up online again. A player that
     * does not answer is a failure, not a track without lyrics.
     */
    suspend fun get(api: ApiClient, t: Track, refresh: Boolean = false): LyricsResult {
        // Lyrics the player has: in the files (always first), or fetched before.
        val p = api.lyrics(t.id)
        val local = p.found && p.source != null && !p.cached
        if (local || (!refresh && p.cached)) {
            val d = LyricsData(p.text, p.synced, p.instrumental, p.source ?: LrcLib.SOURCE)
            return if (p.found || p.instrumental) LyricsResult.Found(d) else LyricsResult.Missing(LyricsMissing.NOT_FOUND)
        }
        if (!onlineEnabled()) return LyricsResult.Missing(LyricsMissing.ONLINE_OFF)
        val d = try {
            withContext(Dispatchers.IO) { lrclib.lookup(t.artist, t.title, t.album, t.durationMs) }
        } catch (e: CancellationException) {
            throw e
        } catch (e: Exception) {
            return LyricsResult.Missing(LyricsMissing.OFFLINE_ERROR, e.message ?: e.toString())
        }
        try {
            api.putLyrics(t.id, d)
        } catch (e: IOException) {
            // They can be shown all the same; the player asks for them again some time.
        }
        return if (d.text != null || d.instrumental) LyricsResult.Found(d) else LyricsResult.Missing(LyricsMissing.NOT_FOUND)
    }
}
