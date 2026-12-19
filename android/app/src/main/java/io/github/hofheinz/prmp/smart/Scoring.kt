package io.github.hofheinz.prmp.smart

import kotlin.math.abs
import kotlin.math.exp
import kotlin.math.ln
import kotlin.math.pow
import kotlin.random.Random

/**
 * Plays of one track, album, artist, genre or decade, with time-decayed
 * sums (each play weighted 0.5^(age / half-life), see [Scoring.profile]).
 * Mutable only while the profile is built.
 */
class Stat {
    /** Plays by outcome, not decayed. */
    var finished = 0
    var partial = 0
    var skipped = 0

    /** Decayed sum of positive signals (finished, partial). */
    var pos = 0.0

    /** Decayed sum of skips. */
    var neg = 0.0
    /** Start of the latest play, epoch ms (0: none). */
    var lastPlayed = 0L

    val plays: Int get() = finished + partial + skipped

    /**
     * Between −1 (always skipped) and +1 (always finished). Few plays stay
     * near 0: [prior] acts like that many neutral plays.
     */
    fun affinity(prior: Double = PRIOR): Double = (pos - neg) / (pos + neg + prior)

    companion object {
        /** Neutral plays assumed by [affinity]: one finished play gives 0.4. */
        const val PRIOR = 1.5
    }
}

/** What a [Stat] is about. */
enum class Facet { TRACK, ALBUM, ARTIST, GENRE, DECADE }

/**
 * What the history says, per facet. Built from all recorded plays by
 * [Scoring.profile]. Keys: [track] by favourite key, [album] by library
 * album id, [artist] by the track's artist name, [genre] by [Scoring.genreKey],
 * [decade] by its first year (1990). [plays] counts all plays, [firstPlay]
 * is the oldest one's start (epoch ms; null: none).
 */
class Profile(
    val track: Map<String, Stat>,
    val album: Map<String, Stat>,
    val artist: Map<String, Stat>,
    val genre: Map<String, Stat>,
    val decade: Map<Int, Stat>,
    val plays: Int,
    val firstPlay: Long?,
    /** Display names: track key → "title — artist", album ID → title, genre key → genre as tagged. */
    val labels: Map<Pair<Facet, String>, String> = emptyMap(),
) {
    /** A name for [key] to show; the key itself if none is known. */
    fun label(facet: Facet, key: String): String = labels[facet to key] ?: key

    companion object {
        val EMPTY = Profile(emptyMap(), emptyMap(), emptyMap(), emptyMap(), emptyMap(), 0, null)
    }
}

/**
 * Favourites as the scorer needs them: track favourite keys, library album
 * ids, artist names.
 */
data class FavoriteSet(
    val tracks: Set<String> = emptySet(),
    val albums: Set<String> = emptySet(),
    val artists: Set<String> = emptySet(),
)

/** How smart shuffle picks. */
data class SmartParams(
    /** 0: stick closely to what is liked; 1: nearly uniform, with a bonus for unplayed tracks. */
    val adventure: Double = 0.4,
    /** A play counts half after this many days, a quarter after twice as many. */
    val halfLifeDays: Double = 30.0,
    /** Keep this many other tracks between two by the same artist. */
    val artistGap: Int = 3,
)

/**
 * The terms of a score: the facets' affinities ([TRACK] … [DECADE]),
 * favourites, a bonus for a track never played or not lately, and the
 * penalties for a track or artist played a short while ago.
 */
enum class ReasonKind {
    TRACK, ALBUM, ARTIST, GENRE, DECADE,
    FAV_TRACK, FAV_ALBUM, FAV_ARTIST,
    NEVER_PLAYED, NOT_RECENT, RECENT, ARTIST_RECENT,
}

/**
 * One term of a track's score. [subject] names the album/artist/genre/decade;
 * [stat] carries the counts behind it; [ago] is a time in ms where relevant.
 */
data class Reason(val kind: ReasonKind, val value: Double, val subject: String = "", val stat: Stat? = null, val ago: Long = 0)

/**
 * A track with its [score] (the sum of the terms, at most about ±6; higher
 * is likelier) and, where asked for, the [reasons] behind it, largest first.
 */
data class Scored(val track: CatalogTrack, val score: Double, val reasons: List<Reason>)

/** A line of the preferences overview. */
data class Preference(val facet: Facet, val name: String, val stat: Stat, val weight: Double)

/**
 * The smart-shuffle model, all on this device and pure (the time is
 * passed in; tests use their own). A track's score is the sum of:
 * - each facet's affinity (−1…+1, see [Stat.affinity]) times its weight
 *   (W_TRACK … W_DECADE);
 * - a bonus per favourite: the track, its album, its artist;
 * - for a track never played, NEVER_PLAYED times the adventure (0…1);
 *   for one not played for NOT_RECENT_DAYS, NOT_RECENT;
 * - RECENT times e^(−age/2 days) for the track's last play, and
 *   ARTIST_RECENT times e^(−age/4 h) for its artist's.
 * [pick] then draws tracks with probability ∝ e^(score/T), the temperature
 * T growing with the adventure ([temperature]), keeping artists apart.
 * Weights and constants are tuned by hand; changing them changes picks only.
 */
object Scoring {
    /** Milliseconds. */
    const val DAY = 86_400_000L
    const val HOUR = 3_600_000L

    // How much each facet's affinity counts.
    const val W_TRACK = 1.0
    const val W_ALBUM = 0.6
    const val W_ARTIST = 0.9
    const val W_GENRE = 0.5
    const val W_DECADE = 0.3
    const val FAV_TRACK = 1.0
    const val FAV_ALBUM = 0.5
    const val FAV_ARTIST = 0.7
    const val NEVER_PLAYED = 0.6
    const val NOT_RECENT = 0.25
    const val NOT_RECENT_DAYS = 90
    const val RECENT = -2.5
    const val RECENT_TAU_DAYS = 2.0
    const val ARTIST_RECENT = -0.6
    const val ARTIST_RECENT_TAU_HOURS = 4.0

    /** Skips count fully, finished plays fully, partial plays a little. */
    private fun signal(o: Outcome): Double = when (o) {
        Outcome.FINISHED -> 1.0
        Outcome.PARTIAL -> 0.3
        Outcome.SKIPPED -> -1.0
    }

    /** A genre as compared: trimmed, lower case; null if blank. */
    fun genreKey(g: String?): String? = g?.trim()?.lowercase()?.takeIf { it.isNotEmpty() }
    /** The decade of [year] (1994 → 1990); null for an unknown year (0). */
    fun decadeOf(year: Int): Int? = if (year > 0) year / 10 * 10 else null

    /** The [Profile] of [plays] as of [now] (epoch ms), decayed by [SmartParams.halfLifeDays]. */
    fun profile(plays: List<Play>, now: Long, params: SmartParams = SmartParams()): Profile {
        val track = HashMap<String, Stat>()
        val album = HashMap<String, Stat>()
        val artist = HashMap<String, Stat>()
        val genre = HashMap<String, Stat>()
        val decade = HashMap<Int, Stat>()
        val labels = HashMap<Pair<Facet, String>, String>()
        val halfLife = params.halfLifeDays * DAY
        for (p in plays) {
            val w = 0.5.pow((now - p.startedAt).coerceAtLeast(0) / halfLife)
            val v = signal(p.outcome) * w
            fun add(s: Stat) {
                when (p.outcome) {
                    Outcome.FINISHED -> s.finished++
                    Outcome.PARTIAL -> s.partial++
                    Outcome.SKIPPED -> s.skipped++
                }
                if (v >= 0) s.pos += v else s.neg -= v
                if (p.startedAt > s.lastPlayed) s.lastPlayed = p.startedAt
            }
            add(track.getOrPut(p.key, ::Stat))
            labels[Facet.TRACK to p.key] = if (p.artist.isEmpty()) p.title else "${p.title} — ${p.artist}"
            if (p.albumId.isNotEmpty()) {
                add(album.getOrPut(p.albumId, ::Stat))
                labels[Facet.ALBUM to p.albumId] = p.album
            }
            if (p.artist.isNotEmpty()) add(artist.getOrPut(p.artist, ::Stat))
            genreKey(p.genre)?.let {
                add(genre.getOrPut(it, ::Stat))
                labels[Facet.GENRE to it] = p.genre!!.trim()
            }
            decadeOf(p.year)?.let { add(decade.getOrPut(it, ::Stat)) }
        }
        return Profile(track, album, artist, genre, decade, plays.size, plays.minOfOrNull { it.startedAt }, labels)
    }

    /**
     * The score of one track and, if [explain], its terms (largest first;
     * terms under 0.05 left out). [now] in epoch ms.
     */
    fun score(
        t: CatalogTrack,
        c: Catalog,
        p: Profile,
        fav: FavoriteSet,
        params: SmartParams,
        now: Long,
        explain: Boolean = false,
    ): Scored {
        var total = 0.0
        val reasons = if (explain) ArrayList<Reason>() else null
        fun term(kind: ReasonKind, value: Double, subject: String = "", stat: Stat? = null, ago: Long = 0) {
            total += value
            if (reasons != null && abs(value) >= 0.05) reasons += Reason(kind, value, subject, stat, ago)
        }
        val album = c.albumOf(t)
        val artist = c.artistOf(t)
        val genre = c.genreOf(t)
        val decade = decadeOf(t.year)

        val ts = p.track[t.key]
        ts?.let { term(ReasonKind.TRACK, W_TRACK * it.affinity(), stat = it) }
        album?.let { a -> p.album[a.id]?.let { term(ReasonKind.ALBUM, W_ALBUM * it.affinity(), a.title, it) } }
        p.artist[artist]?.let { term(ReasonKind.ARTIST, W_ARTIST * it.affinity(), artist, it) }
        genreKey(genre)?.let { g -> p.genre[g]?.let { term(ReasonKind.GENRE, W_GENRE * it.affinity(), genre!!, it) } }
        decade?.let { d -> p.decade[d]?.let { term(ReasonKind.DECADE, W_DECADE * it.affinity(), d.toString(), it) } }

        if (t.key in fav.tracks) term(ReasonKind.FAV_TRACK, FAV_TRACK)
        if (album != null && album.id in fav.albums) term(ReasonKind.FAV_ALBUM, FAV_ALBUM, album.title)
        if (artist in fav.artists || c.artists.getOrNull(album?.artist ?: -1) in fav.artists) term(ReasonKind.FAV_ARTIST, FAV_ARTIST, artist)

        if (ts == null) {
            term(ReasonKind.NEVER_PLAYED, NEVER_PLAYED * params.adventure)
        } else {
            val ago = now - ts.lastPlayed
            if (ago > NOT_RECENT_DAYS * DAY) term(ReasonKind.NOT_RECENT, NOT_RECENT, ago = ago)
            term(ReasonKind.RECENT, RECENT * exp(-ago.toDouble() / (RECENT_TAU_DAYS * DAY)), ago = ago)
        }
        p.artist[artist]?.let {
            val ago = now - it.lastPlayed
            term(ReasonKind.ARTIST_RECENT, ARTIST_RECENT * exp(-ago.toDouble() / (ARTIST_RECENT_TAU_HOURS * HOUR)), artist, ago = ago)
        }
        return Scored(t, total, reasons?.sortedByDescending { abs(it.value) }.orEmpty())
    }

    /** Lower temperature: picks follow the scores closely. 0.25 at adventure 0, 1.5 at 1. */
    fun temperature(adventure: Double): Double = 0.25 + 1.25 * adventure.coerceIn(0.0, 1.0)

    /**
     * Draws [n] tracks at random, each with weight exp(score / temperature),
     * without repeats; leaves [exclude]d tracks out and keeps tracks by the
     * same artist [SmartParams.artistGap] apart (counting [recentArtists],
     * the artists at the end of the queue, oldest first).
     */
    fun pick(
        c: Catalog,
        p: Profile,
        fav: FavoriteSet,
        params: SmartParams,
        n: Int,
        now: Long,
        exclude: Set<Long> = emptySet(),
        recentArtists: List<Int> = emptyList(),
        random: Random = Random.Default,
    ): List<Scored> {
        if (n <= 0) return emptyList()
        val temp = temperature(params.adventure)
        // Exponential race (Efraimidis–Spirakis): the smallest Exp(1)/weight win.
        // In logs, ln E − score/T, which never overflows.
        val race = ArrayList<Pair<Double, CatalogTrack>>(c.tracks.size)
        for (t in c.tracks) {
            if (t.id in exclude) continue
            val s = score(t, c, p, fav, params, now).score
            val e = -ln(1.0 - random.nextDouble())
            race += (ln(e) - s / temp) to t
        }
        race.sortBy { it.first }
        val out = ArrayList<CatalogTrack>(n)
        val window = ArrayDeque(recentArtists.takeLast(params.artistGap))
        val deferred = ArrayList<CatalogTrack>()
        fun take(t: CatalogTrack) {
            out += t
            window.addLast(t.artist)
            while (window.size > params.artistGap) window.removeFirst()
        }
        for ((_, t) in race) {
            if (out.size >= n) break
            // A deferred track goes first as soon as its artist is free again.
            val ready = deferred.indexOfFirst { it.artist !in window }
            if (ready >= 0) take(deferred.removeAt(ready))
            if (out.size >= n) break
            if (t.artist in window) deferred += t else take(t)
        }
        // The race is over: drain the deferred ones, keeping the gap while
        // possible; with too few artists, relax it rather than return too little.
        while (out.size < n && deferred.isNotEmpty()) {
            val ready = deferred.indexOfFirst { it.artist !in window }
            take(deferred.removeAt(if (ready >= 0) ready else 0))
        }
        return out.map { score(it, c, p, fav, params, now, explain = true) }
    }

    /** The strongest likes (or, with [disliked], skips) per facet, for the overview. */
    fun preferences(p: Profile, facet: Facet, limit: Int = 10, disliked: Boolean = false): List<Preference> {
        val weight = when (facet) {
            Facet.TRACK -> W_TRACK
            Facet.ALBUM -> W_ALBUM
            Facet.ARTIST -> W_ARTIST
            Facet.GENRE -> W_GENRE
            Facet.DECADE -> W_DECADE
        }
        val entries: List<Pair<String, Stat>> = when (facet) {
            Facet.TRACK -> p.track.toList()
            Facet.ALBUM -> p.album.toList()
            Facet.ARTIST -> p.artist.toList()
            Facet.GENRE -> p.genre.toList()
            Facet.DECADE -> p.decade.map { (k, v) -> k.toString() to v }
        }
        return entries
            .map { (key, s) -> Preference(facet, p.label(facet, key), s, weight * s.affinity()) }
            .filter { if (disliked) it.weight < -0.05 else it.weight > 0.05 }
            .sortedWith(
                if (disliked) compareBy<Preference> { it.weight }.thenByDescending { it.stat.neg }
                else compareByDescending<Preference> { it.weight }.thenByDescending { it.stat.pos },
            )
            .take(limit)
    }
}
