package io.github.hofheinz.prmp.data

import android.content.ContentValues
import android.content.Context
import android.database.sqlite.SQLiteDatabase
import android.database.sqlite.SQLiteOpenHelper

/** What a photo was when it was dealt with: another [modified] or [size] makes it a new one. */
data class UploadMark(val modified: Long, val size: Long)

/**
 * Which photos of this device each player has got, and the fingerprints of
 * those looked at, so that they are not read and asked about again each time;
 * in the app's private storage only.
 *
 * SQLite database `uploads.db`, tables `photos` and `prints` (schema version
 * 2; a new version needs [onUpgrade]). All calls block on disk and are synchronised:
 * call them on [kotlinx.coroutines.Dispatchers.IO].
 */
class UploadRecord(context: Context) : SQLiteOpenHelper(context, "uploads.db", null, 2) {
    override fun onCreate(db: SQLiteDatabase) {
        db.execSQL(
            """CREATE TABLE photos(
                server INTEGER NOT NULL,
                id INTEGER NOT NULL,
                modified INTEGER NOT NULL,
                size INTEGER NOT NULL,
                there INTEGER NOT NULL,
                PRIMARY KEY(server, id)) WITHOUT ROWID""",
        )
        prints(db)
    }

    override fun onUpgrade(db: SQLiteDatabase, oldVersion: Int, newVersion: Int) {
        if (oldVersion < 2) prints(db)
    }

    /** `places`: read with the place the photo was taken at (it reads differently without). */
    private fun prints(db: SQLiteDatabase) = db.execSQL(
        """CREATE TABLE prints(
            id INTEGER PRIMARY KEY,
            modified INTEGER NOT NULL,
            size INTEGER NOT NULL,
            places INTEGER NOT NULL,
            print TEXT NOT NULL)""",
    )

    /** The fingerprint of photo [p], read with its [places] or without; null if it is not known. */
    @Synchronized
    fun print(p: PhonePhoto, places: Boolean): String? = readableDatabase
        .rawQuery(
            "SELECT print FROM prints WHERE id = ? AND modified = ? AND size = ? AND places = ?",
            arrayOf(p.id, p.modified, p.size, if (places) 1 else 0).map { it.toString() }.toTypedArray(),
        ).use { c -> if (c.moveToNext()) c.getString(0) else null }

    /** The fingerprint of [p] is [print]. */
    @Synchronized
    fun addPrint(p: PhonePhoto, places: Boolean, print: String) {
        val row = ContentValues().apply {
            put("id", p.id)
            put("modified", p.modified)
            put("size", p.size)
            put("places", if (places) 1 else 0)
            put("print", print)
        }
        writableDatabase.insertWithOnConflict("prints", null, row, SQLiteDatabase.CONFLICT_REPLACE)
    }

    /** Photo [p] is dealt with for player [server]: it is [there], or the player cannot read it. */
    @Synchronized
    fun add(server: Long, p: PhonePhoto, there: Boolean) {
        val row = ContentValues().apply {
            put("server", server)
            put("id", p.id)
            put("modified", p.modified)
            put("size", p.size)
            put("there", if (there) 1 else 0)
        }
        writableDatabase.insertWithOnConflict("photos", null, row, SQLiteDatabase.CONFLICT_REPLACE)
    }

    /** What is dealt with for [server], by MediaStore's ID. */
    @Synchronized
    fun done(server: Long): Map<Long, UploadMark> = readableDatabase
        .rawQuery("SELECT id, modified, size FROM photos WHERE server = ?", arrayOf(server.toString())).use { c ->
            buildMap { while (c.moveToNext()) put(c.getLong(0), UploadMark(c.getLong(1), c.getLong(2))) }
        }

    /** How many photos [server] has got from this device. */
    @Synchronized
    fun count(server: Long): Int = readableDatabase
        .rawQuery("SELECT COUNT(*) FROM photos WHERE server = ? AND there = 1", arrayOf(server.toString())).use { c ->
            if (c.moveToNext()) c.getInt(0) else 0
        }

    /** Forget all of it: Android made its list of photos anew, with other IDs. */
    @Synchronized
    fun clear() {
        writableDatabase.delete("photos", null, null)
        writableDatabase.delete("prints", null, null)
    }
}
