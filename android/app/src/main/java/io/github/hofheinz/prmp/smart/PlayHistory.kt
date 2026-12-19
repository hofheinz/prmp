package io.github.hofheinz.prmp.smart

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import java.time.Instant

/**
 * The listening history, in the app's private storage only: it is never
 * sent to the player or anywhere else (and excluded from backups). It can be
 * exported to a file the user picks, and deleted.
 *
 * SQLite database `history.db`, table `plays` (schema version 1; a new
 * version needs [onUpgrade]). All calls block on disk and are
 * synchronised: call them on [kotlinx.coroutines.Dispatchers.IO].
 */
class PlayHistory(context: Context) : SQLiteOpenHelper(context, "history.db", null, 1) {
    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """CREATE TABLE plays(
                id INTEGER PRIMARY KEY,
                started_at INTEGER NOT NULL,
                key TEXT NOT NULL,
                track_id INTEGER NOT NULL,
                title TEXT NOT NULL,
                artist TEXT NOT NULL,
                album TEXT NOT NULL,
                album_id TEXT NOT NULL,
                genre TEXT,
                year INTEGER NOT NULL,
                duration_ms INTEGER NOT NULL,
                played_ms INTEGER NOT NULL,
                outcome TEXT NOT NULL)""",
        )
        db.execSQL("CREATE INDEX plays_started ON plays(started_at)")
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) = Unit

    /** Record one play. */
    @Synchronized
    fun add(p: Play) {
        writableDatabase.insert(
            "plays",
            null,
            ContentValues().apply {
                put("started_at", p.startedAt)
                put("key", p.key)
                put("track_id", p.trackId)
                put("title", p.title)
                put("artist", p.artist)
                put("album", p.album)
                put("album_id", p.albumId)
                put("genre", p.genre)
                put("year", p.year)
                put("duration_ms", p.durationMs)
                put("played_ms", p.playedMs)
                put("outcome", p.outcome.wire)
            },
        )
    }

    /** All plays, oldest first (or the newest [limit], newest first). */
    @Synchronized
    fun all(limit: Int? = null): List<Play> {
        val order = if (limit == null) "started_at" else "started_at DESC"
        readableDatabase.query("plays", null, null, null, null, null, order, limit?.toString()).use { c ->
            val col = { name: String -> c.getColumnIndexOrThrow(name) }
            val out = ArrayList<Play>(c.count)
            while (c.moveToNext()) {
                out += Play(
                    startedAt = c.getLong(col("started_at")),
                    key = c.getString(col("key")),
                    trackId = c.getLong(col("track_id")),
                    title = c.getString(col("title")),
                    artist = c.getString(col("artist")),
                    album = c.getString(col("album")),
                    albumId = c.getString(col("album_id")),
                    genre = c.getString(col("genre")),
                    year = c.getInt(col("year")),
                    durationMs = c.getLong(col("duration_ms")),
                    playedMs = c.getLong(col("played_ms")),
                    outcome = Outcome.of(c.getString(col("outcome"))),
                )
            }
            return out
        }
    }

    /** How many plays are recorded. */
    @Synchronized
    fun count(): Int = readableDatabase.rawQuery("SELECT count(*) FROM plays", null).use { if (it.moveToFirst()) it.getInt(0) else 0 }

    /** Delete every play. */
    @Synchronized
    fun clear() {
        writableDatabase.delete("plays", null, null)
    }

    companion object {
        private val CSV_HEADER = listOf(
            "started", "title", "artist", "album", "genre", "year", "duration_s", "played_s", "outcome", "key", "album_id",
        )

        /** Characters that make a spreadsheet read a cell as a formula. */
        private const val FORMULA_START = "=+-@\t\r"

        private fun csvField(raw: String): String {
            // A title such as "=HYPERLINK(…)" stays text in a spreadsheet.
            val s = if (raw.firstOrNull()?.let { it in FORMULA_START } == true) "'$raw" else raw
            return if (s.any { it == ',' || it == '"' || it == '\n' || it == '\r' }) "\"" + s.replace("\"", "\"\"") + "\"" else s
        }

        /**
         * [plays] as CSV (RFC 4180, CRLF, a header line): times ISO-8601 UTC,
         * durations in whole seconds. A text that starts as a formula would
         * (`=`, `+`, `-`, `@`) gets a leading `'`, so that spreadsheets show
         * it instead of running it; the JSON export keeps texts as they are.
         */
        fun toCsv(plays: List<Play>): String = buildString {
            append(CSV_HEADER.joinToString(",")).append("\r\n")
            for (p in plays) {
                append(
                    listOf(
                        Instant.ofEpochMilli(p.startedAt).toString(), p.title, p.artist, p.album, p.genre.orEmpty(),
                        if (p.year > 0) p.year.toString() else "", (p.durationMs / 1000).toString(),
                        (p.playedMs / 1000).toString(), p.outcome.wire, p.key, p.albumId,
                    ).joinToString(",") { csvField(it) },
                ).append("\r\n")
            }
        }

        /**
         * [plays] as JSON `{"format": "prmp-history", "version": 1, "plays": [...]}`:
         * times ISO-8601 UTC, durations in ms; genre and year only where known.
         */
        fun toJson(plays: List<Play>): String = buildJsonObject {
            put("format", "prmp-history")
            put("version", 1)
            put(
                "plays",
                buildJsonArray {
                    for (p in plays) {
                        add(
                            buildJsonObject {
                                put("started", Instant.ofEpochMilli(p.startedAt).toString())
                                put("title", p.title)
                                put("artist", p.artist)
                                put("album", p.album)
                                put("album_id", p.albumId)
                                p.genre?.let { put("genre", it) }
                                if (p.year > 0) put("year", p.year)
                                put("duration_ms", p.durationMs)
                                put("played_ms", p.playedMs)
                                put("outcome", p.outcome.wire)
                                put("key", p.key)
                            },
                        )
                    }
                },
            )
        }.toString()
    }
}
