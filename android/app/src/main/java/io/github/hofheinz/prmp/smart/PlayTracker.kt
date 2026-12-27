package io.github.hofheinz.prmp.smart

import io.github.hofheinz.prmp.api.PlayState
import io.github.hofheinz.prmp.api.PlayerStatus
import io.github.hofheinz.prmp.api.Track

/**
 * How a play ended ([wire]: as stored and exported). [PlayTracker] decides:
 * finished from 85 % heard or ended within 4 s of the end; skipped under
 * 40 %; partial in between.
 */
enum class Outcome(val wire: String) {
    /** Played to (nearly) the end. */
    FINISHED("finished"),

    /** A good part was heard, then something else was chosen. */
    PARTIAL("partial"),

    /** Left early. */
    SKIPPED("skipped"),
    ;

    companion object {
        /** The outcome stored as [wire]; [PARTIAL] for anything unknown. */
        fun of(wire: String): Outcome = entries.firstOrNull { it.wire == wire } ?: PARTIAL
    }
}

/** One recorded play; names are stored so the history stays readable on its own. */
data class Play(
    /** When the track started, epoch ms. */
    val startedAt: Long,
    /** The track's favourite key (recording MBID or `path:…`), stable across rescans. */
    val key: String,
    val trackId: Long,
    val title: String,
    val artist: String,
    val album: String,
    val albumId: String,
    /** As tagged, trimmed; null: none. */
    val genre: String?,
    /** 0: unknown. */
    val year: Int,
    /** The track's length and how much of it was heard, in ms. */
    val durationMs: Long,
    val playedMs: Long,
    val outcome: Outcome,
)

/** The year of a tag date ("1994-05-02" → 1994); 0 if none or implausible. */
fun yearOf(date: String?): Int = date?.take(4)?.toIntOrNull()?.takeIf { it in 1000..2999 } ?: 0

/**
 * Turns the player's status stream into [Play]s. The player sends a status
 * whenever something changes (track, state, seek), so the listening time is
 * the playing time between consecutive updates. Pure: times come from the
 * caller, which makes it testable.
 *
 * Only music counts (the queue's current item); plays under
 * [MIN_LISTEN_MS] are not recorded, and a gap without updates longer than
 * the rest of the track plus [GAP_SLACK_MS] (the app was away) makes the
 * play unknown and drops it. Not thread-safe: feed it from one coroutine.
 */
class PlayTracker {
    private var item: Long? = null
    private var track: Track? = null
    private var startedAt = 0L
    private var listened = 0L
    private var last: PlayerStatus? = null
    private var lastAt = 0L

    /**
     * Feed one status, received at [at] (monotonic ms) and [wall] (epoch ms).
     * Returns the play that ended with it, if any.
     */
    fun onStatus(s: PlayerStatus, at: Long, wall: Long): Play? {
        var ended: Play? = null
        val prev = last
        var prevPos = prev?.positionMs ?: 0L
        var uncertain = false
        if (prev != null && track != null) {
            val dur = prev.durationMs ?: track?.durationMs ?: 0L
            if (prev.state == PlayState.PLAYING) {
                val gap = (at - lastAt).coerceAtLeast(0)
                val remaining = if (dur > 0) (dur - prev.positionMs).coerceAtLeast(0) else gap
                // A long silence (app away) that outlasts the track: unknown what happened.
                if (gap > remaining + GAP_SLACK_MS) uncertain = true
                val delta = minOf(gap, remaining)
                listened += delta
                prevPos = prev.positionMs + delta
            }
        }
        val newItem = s.current?.itemId
        val restarted = newItem != null && newItem == item && prev != null &&
            nearEnd(prevPos, prev.durationMs) && s.positionMs < RESTART_MS
        if (newItem != item || restarted) {
            if (!uncertain) ended = finish(prevPos, prev?.durationMs)
            item = newItem
            track = s.current?.track
            startedAt = wall - s.positionMs.coerceAtLeast(0)
            // Usually 0; if the app connects mid-track, assume it was heard so far.
            listened = if (restarted) 0 else s.positionMs.coerceAtLeast(0)
        }
        last = s
        lastAt = at
        return ended
    }

    private fun nearEnd(pos: Long, dur: Long?): Boolean = dur != null && dur > 0 && pos >= dur - END_SLACK_MS

    private fun finish(lastPos: Long, durationMs: Long?): Play? {
        val t = track ?: return null
        if (listened < MIN_LISTEN_MS) return null
        val dur = durationMs ?: t.durationMs ?: 0L
        val fraction = if (dur > 0) listened.toDouble() / dur else 0.0
        val outcome = when {
            nearEnd(lastPos, dur) || fraction >= 0.85 -> Outcome.FINISHED
            fraction < SKIP_FRACTION -> Outcome.SKIPPED
            else -> Outcome.PARTIAL
        }
        return Play(
            startedAt = startedAt,
            key = t.favoriteKey,
            trackId = t.id,
            title = t.title,
            artist = t.artist,
            album = t.album,
            albumId = t.albumId,
            genre = t.genre?.trim()?.takeIf { it.isNotEmpty() },
            year = yearOf(t.originalDate ?: t.date),
            durationMs = dur,
            playedMs = listened,
            outcome = outcome,
        )
    }

    companion object {
        const val MIN_LISTEN_MS = 1_000L
        const val END_SLACK_MS = 4_000L
        const val RESTART_MS = 5_000L
        const val GAP_SLACK_MS = 15_000L
        const val SKIP_FRACTION = 0.4
    }
}
